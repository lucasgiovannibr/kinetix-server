-- Boss Difficulty System: janela de selecao (pacotes 0x2F servidor->cliente e 0xC2 cliente->servidor) e dados dos bosses.
-- Camada de protocolo sobre libs/systems/boss_difficulty.lua. Layout e sentido lidos do client.exe 15.40 (Fase 6 do guia 24):
-- parser 14065e240, tradutor protobuf -> TBossDifficultySelectionDialogData 1402e7050, controller 140146cf0 e 140343960.
--
-- 0x2F (servidor -> cliente):
--   u8 tipo. 0 = janela completa, 1 = fechar (sem payload), 2 = so atualizacao.
--   tipo 0: u32 id da selecao (o cliente devolve no 0xC2; usamos o raceId, ASSUMED(15.40) o que o oficial usa),
--           bool (0 = quem recebe e o lider: isActiveUser = bool == 0), u16 raceId, u16 lowestDifficulty,
--           u16 highestDifficultyOfGroup, u16 personalHighestDifficulty, u32 bonus de azar em milesimos (/1000.0),
--           string x5 (nomes dos jogadores dos campos; ASSUMED(15.40))
--   tipo 0 e 2: u16 nivel selecionado, u8 n + n strings (contras), u8 n + n strings (pros)
-- 0xC2 (cliente -> servidor): u32 id da selecao, u8 acao, [u16 nivel nas acoes 0 e 2]
--   0 = Start Fight (so o lider envia), 1 = Cancel (qualquer jogador), 2 = o lider mudou o nivel. 3 o cliente nao envia.

local BD = BossDifficulty

BD.SERVER_PACKET = 0x2F
BD.CLIENT_PACKET = 0xC2
BD.COOLDOWN_OPCODE = 229
BD.WINDOW_FULL = 0
BD.WINDOW_CLOSE = 1 -- ASSUMED(15.40)
BD.WINDOW_UPDATE = 2
BD.ACTION_START = 0
BD.ACTION_CANCEL = 1
BD.ACTION_SELECT = 2
BD.PITY_SCALE = 1000
BD.WATCH_INTERVAL = 1000 -- ms: a janela fecha para todos se alguem entrar ou sair dos campos de alavanca

BD.bossInfo = {}
BD.windows = {} -- [chave do boss] = janela
BD.windowOf = {} -- [playerId] = janela

----------------------------------------------------------------------------------------------------
-- Textos por boss (Fandom, Boss Difficulty System, lido em 2026-12-04; limiares deduzidos do valor do loot)
----------------------------------------------------------------------------------------------------

---@param name string
---@param info table { mechanics = {[level] = string[]}, items = { {level=, text=, itemId=} } (na ordem da janela), titles = {[level] = string}, extra = function(level): string[], levelItems = { {itemId=, level=, factor=function(level): number} } }
function BD.registerBossInfo(name, info)
	BD.bossInfo[name:lower()] = info
end

local RAS = "'Radiant attire scraps' added to loot pool."
local CIB = "'Cloud in a Bottle' added to loot pool."
local RAS_ID = 54640 -- scraps of a radiant attire
local CIB_ID = 54651 -- cloud in a bottle
local SIGIL_ID = 54480 -- auric moon sigil

-- Chance do sigil pelo texto da janela: 1,25% no nivel 25 e +0,05% por nivel. ASSUMED(15.30): chance absoluta (o loot da
-- Phosphorus tem o sigil com 1,25%, entao o fator e a razao entre as duas). Abaixo do 25 o sigil nao cai (post citado no Fandom).
local function sigilPercent(level)
	return 1.25 + 0.05 * (level - 25)
end

BD.registerBossInfo("Mimar Haffar", {
	mechanics = {
		[10] = { "Players may randomly switch positions.", "Some minions gain increased movement speed." },
		[25] = { "Barriers break more frequently.", "Custodians explode on death." },
	},
	items = { { level = 10, text = CIB, itemId = CIB_ID }, { level = 5, text = RAS, itemId = RAS_ID } },
	titles = { [1] = "Lamp Breaker", [20] = "Djinn Dominator" },
})

BD.registerBossInfo("Maior Domus", {
	mechanics = {
		[10] = { "Guardians spawn around soul plates.", "Two curses at once, explosion radius increased.", "Entering soul plates inflicts rooting." },
		[25] = { "Guardians gain a death effect.", "Entering charged soul plates deals percentage-based damage." },
	},
	items = { { level = 10, text = CIB, itemId = CIB_ID }, { level = 7, text = RAS, itemId = RAS_ID } },
	titles = { [1] = "Pit Fighter", [20] = "Armor Breaker" },
})

BD.registerBossInfo("Phosphorus", {
	mechanics = {
		[10] = {
			"Stage 1: Protectors also spawn during the damage phase.",
			"Stage 1: When a rival spawns, augurs appear at its destination.",
			"Stage 2: Sentinels create storm-boosting fields on death.",
			"Stage 3: Draining fields appear in the boss room.",
		},
		[25] = { "Stage 3: Area damage spells affect the boss room.", "Stage 3: More draining fields appear in the boss room." },
	},
	items = { { level = 10, text = CIB, itemId = CIB_ID }, { level = 5, text = RAS, itemId = RAS_ID } },
	titles = { [1] = "Light Reaver", [20] = "Eclipse Bringer" },
	extra = function(level)
		if level >= 25 then
			return { string.format("Probability to drop 'auric moon sigil' increased by %s%%.", tostring(sigilPercent(level))) }
		end
		return {}
	end,
	levelItems = {
		{
			itemId = SIGIL_ID,
			level = 25,
			factor = function(level)
				return sigilPercent(level) / 1.25
			end,
		},
	},
})

-- Pecas do pity (fase 7). Mimar Haffar, Maior Domus e Phosphorus pela tabela de loot do Fandom (lida em 2026-12-05);
-- ASSUMED(15.30): Moonsilver Nimbus Hat na Mimar Haffar e as armas Moonsilver sem fonte de drop na Phosphorus.
-- ASSUMED(15.40): as botas "corrupted moonsilver" no Banner's Nemesis, com pity so ate o 1o drop.
BD.registerPityItems(2812, { 53229, 53232, 53231 }) -- Mimar Haffar
BD.registerPityItems(2815, { 53233, 53230 }) -- Maior Domus
BD.registerPityItems(2826, { 53209, 53207, 53221, 53219, 53225, 53211, 53213, 53215, 53217, 53223, 53227 }) -- Phosphorus
BD.registerPityItems(2902, { 55131, 55132, 55228, 55229, 55230 }, true) -- Banner's Nemesis

--- Fatores de chance por item no bau (7.2): item da janela abaixo do nivel = 0 (ainda fora do "loot pool"), item com
--- chance por nivel (sigil) = fator do nivel, e o pity das pecas Moonsilver multiplicado por cima.
---@param player Player
---@param raceId number
---@param bossName string
---@param level number
---@return table|nil itemId -> fator
function BD.lootItemFactors(player, raceId, bossName, level)
	local factors = {}
	local any = false
	for itemId, factor in pairs(BD.pityItemFactors(player, raceId) or {}) do
		factors[itemId] = factor
		any = true
	end
	local info = BD.bossInfo[bossName:lower()]
	if info then
		for _, entry in ipairs(info.items or {}) do
			if entry.itemId and level < entry.level then
				factors[entry.itemId] = 0
				any = true
			end
		end
		for _, entry in ipairs(info.levelItems or {}) do
			factors[entry.itemId] = level < entry.level and 0 or (factors[entry.itemId] or 1) * entry.factor(level)
			any = true
		end
	end
	return any and factors or nil
end

--- O personagem ja tem o titulo? (F9) Os titulos destes bosses ainda nao existem no Canary (Fase 5), entao por enquanto a
--- linha aparece sempre. ASSUMED(15.30): a linha some quando o personagem ja tem o titulo (print do nivel 4 sem a linha,
--- teaser oficial do nivel 5 com a linha para um personagem que ainda nao tinha vencido).
---@param player Player|nil
---@param title string
---@return boolean
function BD.hasTitle(player, title)
	if not player or not player.getTitles then
		return false
	end
	for _, owned in ipairs(player:getTitles() or {}) do
		if owned.name == title then
			return true
		end
	end
	return false
end

--- Linhas da janela para um nivel: contras (1a lista, icone bds_con_icon) e pros (2a lista, icone bds_pro_icon).
--- Ordem dos pros pelo teaser oficial do nivel 5 (loot, item, titulo) e, no que o teaser nao mostra, pelo wiki: o sigil e
--- o Cloud in a Bottle antes do Radiant attire scraps, o titulo do nivel 20 depois do titulo de entrada (ASSUMED(15.30)).
---@param bossKey string
---@param level number
---@param player Player|nil quem recebe a janela (esconde o titulo que ele ja tem)
---@return string[] cons, string[] pros
function BD.describe(bossKey, level, player)
	level = BD.clampLevel(level)
	local mods = BD.modifiers(level)
	local info = BD.bossInfo[bossKey:lower()] or {}
	local cons, pros = {}, {}
	if level == 0 then
		-- No nivel 0 o que se perde e contra e o dano menor e pro (classes diff-con/diff-pro do wiki).
		cons[#cons + 1] = "No Boss Loot."
		cons[#cons + 1] = "No Bosstiary Progress."
		pros[#pros + 1] = "All characters and their summons receive 50% less damage."
		return cons, pros
	end
	if mods.damageTaken > 0 then
		cons[#cons + 1] = string.format("All characters and their summons receive %d%% more damage.", mods.damageTaken)
		cons[#cons + 1] = string.format("Hit points of monsters increased by %d%%.", mods.hp)
	end
	local thresholds = {}
	for threshold in pairs(info.mechanics or {}) do
		thresholds[#thresholds + 1] = threshold
	end
	table.sort(thresholds)
	for _, threshold in ipairs(thresholds) do
		if level >= threshold then
			for _, line in ipairs(info.mechanics[threshold]) do
				cons[#cons + 1] = line
			end
		end
	end
	if mods.loot > 0 then
		pros[#pros + 1] = string.format("%d%% more loot.", mods.loot)
	end
	if info.extra then
		for _, line in ipairs(info.extra(level)) do
			pros[#pros + 1] = line
		end
	end
	-- Itens na ordem do wiki (Cloud in a Bottle antes de Radiant attire scraps), nao na ordem do limiar.
	for _, entry in ipairs(info.items or {}) do
		if level >= entry.level then
			pros[#pros + 1] = entry.text
		end
	end
	local titleLevels = {}
	for threshold in pairs(info.titles or {}) do
		titleLevels[#titleLevels + 1] = threshold
	end
	table.sort(titleLevels)
	for _, threshold in ipairs(titleLevels) do
		local title = info.titles[threshold]
		if level >= threshold and not BD.hasTitle(player, title) then
			pros[#pros + 1] = string.format("Title '%s' unlocked.", title)
		end
	end
	return cons, pros
end

--- Bonus de drop do pity no u32 da janela: o cliente divide por 1000 e mostra em % (75000 = "75%").
---@param player Player
---@param raceId number
---@return number
function BD.getPityBonus(player, raceId)
	return math.floor(BD.getPity(player, raceId) * 1000 + 0.5)
end

----------------------------------------------------------------------------------------------------
-- Pacotes
----------------------------------------------------------------------------------------------------

---@param player Player
---@return boolean
function BD.isWindowClient(player)
	local client = player:getClient()
	return client.otcr == true and client.version >= 1540
end

---@param players Player[]
---@return boolean
function BD.windowsSupported(players)
	if #players == 0 then
		return false
	end
	for _, p in ipairs(players) do
		if not BD.isWindowClient(p) then
			return false
		end
	end
	return true
end

local function addStringList(msg, lines)
	msg:addByte(#lines)
	for _, line in ipairs(lines) do
		msg:addString(line)
	end
end

---@param player Player
---@param window table
---@param mode number WINDOW_FULL or WINDOW_UPDATE
---@param level number|nil nivel mostrado (padrao: o selecionado)
function BD.sendWindow(player, window, mode, level)
	level = level or window.level
	local effects, rewards = BD.describe(window.key, level, player)
	local msg = NetworkMessage()
	msg:addByte(BD.SERVER_PACKET)
	msg:addByte(mode)
	if mode == BD.WINDOW_FULL then
		msg:addU32(window.raceId) -- id da selecao, devolvido no 0xC2
		msg:addByte(player:getId() == window.leaderId and 0 or 1) -- 0 = lider (isActiveUser = bool == 0)
		msg:addU16(window.raceId)
		msg:addU16(BD.MIN_LEVEL) -- lowestDifficulty
		msg:addU16(window.cap) -- highestDifficultyOfGroup: teto do grupo, limite do seletor
		msg:addU16(BD.getUnlocked(player, window.raceId)) -- personalHighestDifficulty
		msg:addU32(BD.getPityBonus(player, window.raceId))
		-- the five strings of the official packet: the names of the players on the lever fields (ASSUMED(15.40); the boss name
		-- and its outfit come from the race id)
		for i = 1, 5 do
			msg:addString(window.playerNames[i] or "")
		end
	end
	msg:addU16(level)
	addStringList(msg, effects)
	addStringList(msg, rewards)
	msg:sendToPlayer(player)
	if mode == BD.WINDOW_FULL then
		-- EXTENSION (not in the official packet), sent apart so the 0x2F layout stays official: extended opcode with the
		-- cooldown mask (bit i-1 = the player of string i is on cooldown for this boss)
		player:sendExtendedOpcode(BD.COOLDOWN_OPCODE, tostring(window.cooldownMask or 0))
	end
end

---@param player Player
local function sendClose(player)
	local msg = NetworkMessage()
	msg:addByte(BD.SERVER_PACKET)
	msg:addByte(BD.WINDOW_CLOSE)
	msg:sendToPlayer(player)
end

----------------------------------------------------------------------------------------------------
-- Janela
----------------------------------------------------------------------------------------------------

--- Assinatura de quem esta nos campos da alavanca (para detectar quem entra ou sai).
local function leverSignature(bossLever)
	local ids = {}
	for _, v in ipairs(bossLever.playerPositions) do
		local tile = Tile(Position(v.pos))
		if tile then
			for _, creature in ipairs(tile:getCreatures() or {}) do
				if creature:isPlayer() then
					ids[#ids + 1] = creature:getId()
				end
			end
		end
	end
	table.sort(ids)
	return table.concat(ids, ",")
end

local function forEachPlayer(window, func)
	for _, playerId in ipairs(window.playerIds) do
		local p = Player(playerId)
		if p then
			func(p)
		end
	end
end

---@param window table
---@param notify boolean|nil avisar os jogadores com o pacote de fechar (padrao: sim)
---@param skipPlayerId number|nil jogador que nao recebe o aviso (quem saiu do jogo)
function BD.closeWindow(window, notify, skipPlayerId)
	if window.closed then
		return
	end
	window.closed = true
	if BD.windows[window.key] == window then
		BD.windows[window.key] = nil
	end
	forEachPlayer(window, function(p)
		if BD.windowOf[p:getId()] == window then
			BD.windowOf[p:getId()] = nil
		end
		if notify ~= false and p:getId() ~= skipPlayerId then
			sendClose(p)
		end
	end)
end

local function watch(window)
	if window.closed then
		return
	end
	if leverSignature(window.lever) ~= window.signature then
		BD.closeWindow(window)
		return
	end
	addEvent(watch, BD.WATCH_INTERVAL, window)
end

--- Jogador em espera para enfrentar o boss de novo (GOD e GM nao tem espera, como na alavanca).
---@param bossLever BossLever
---@param p Player
---@return boolean
function BD.onCooldown(bossLever, p)
	if p:getGroup():getId() >= GROUP_TYPE_GOD or p:getAccountType() >= ACCOUNT_TYPE_GAMEMASTER then
		return false
	end
	return bossLever:lastEncounterTime(p) > os.time()
end

---@param bossLever BossLever
---@param players Player[]
---@return number mask
local function cooldownMaskOf(bossLever, players)
	local mask = 0
	for i, p in ipairs(players) do
		if i <= 5 and BD.onCooldown(bossLever, p) then
			mask = bit.bor(mask, bit.lshift(1, i - 1))
		end
	end
	return mask
end

--- Abre a janela para todos os jogadores dos campos da alavanca. Chamado pela alavanca depois de validar tudo.
---@param bossLever BossLever
---@param leader Player
---@param players Player[]
---@return table window
function BD.openWindow(bossLever, leader, players)
	local key = bossLever.name
	local previous = BD.windows[key]
	if previous then
		BD.closeWindow(previous)
	end
	local mType = MonsterType(key)
	local raceId = mType:raceId()
	local window = {
		key = key,
		lever = bossLever,
		raceId = raceId,
		bossName = mType:getName(),
		leaderId = leader:getId(),
		leaderName = leader:getName(),
		playerIds = {},
		signature = leverSignature(bossLever),
	}
	for _, p in ipairs(players) do
		window.playerIds[#window.playerIds + 1] = p:getId()
	end
	window.cooldownMask = cooldownMaskOf(bossLever, players)
	window.playerNames = {}
	for i, p in ipairs(players) do
		if i <= 5 then
			window.playerNames[i] = p:getName()
		end
	end
	window.cap = BD.groupCap(players, raceId)
	window.level = BD.clampToCap(BD.selection[tostring(leader:getGuid()) .. ":" .. key] or BD.DEFAULT_LEVEL, window.cap)
	BD.windows[key] = window
	for _, p in ipairs(players) do
		BD.windowOf[p:getId()] = window
		BD.sendWindow(p, window, BD.WINDOW_FULL)
	end
	addEvent(watch, BD.WATCH_INTERVAL, window)
	return window
end

--- Trata o pacote 0xC2. Devolve true quando o byte foi consumido.
---@param player Player
---@param msg NetworkMessage
---@return boolean
function BD.handlePacket(player, msg)
	if msg:getUnreadBytes() < 5 then
		return true
	end
	local bossId = msg:getU32()
	local action = msg:getByte()
	local level = nil
	if (action == BD.ACTION_START or action == BD.ACTION_SELECT) and msg:getUnreadBytes() >= 2 then
		level = msg:getU16()
	end
	local window = BD.windowOf[player:getId()]
	if not window or window.closed or window.raceId ~= bossId then
		return true
	end
	local isLeader = player:getId() == window.leaderId

	if action == BD.ACTION_SELECT then
		if not isLeader or not level then
			return true
		end
		-- um valor acima do teto volta ao maximo permitido, como na janela oficial
		window.level = BD.clampToCap(level, window.cap)
		forEachPlayer(window, function(p)
			BD.sendWindow(p, window, BD.WINDOW_UPDATE)
		end)
	elseif action == BD.ACTION_START then
		if not isLeader then
			return true
		end
		if leverSignature(window.lever) ~= window.signature then
			BD.closeWindow(window)
			return true
		end
		-- someone in cooldown: Start Fight is disabled in the window; ignore a forged request
		if window.cooldownMask ~= 0 then
			return true
		end
		-- o cliente oficial manda o nivel junto do Start; vale o mesmo limite do grupo
		local lever, chosen = window.lever, level and BD.clampToCap(level, window.cap) or window.level
		BD.closeWindow(window)
		lever:onUse(player, chosen)
	elseif action == BD.ACTION_CANCEL then
		-- ASSUMED(15.40): o Cancel de qualquer jogador fecha a janela para todos (como sair de um campo)
		BD.closeWindow(window)
	end
	return true
end

---@param playerId number
function BD.dropWindowPlayer(playerId)
	local window = BD.windowOf[playerId]
	if window then
		-- os outros jogadores dos campos precisam do aviso para fechar a janela no cliente
		BD.closeWindow(window, true, playerId)
	end
end
