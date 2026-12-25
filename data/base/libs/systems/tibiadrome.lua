-- Tibiadrome (Summer Update 2021, 12.70): arena de ondas com rotacao de 2 semanas.
-- Regras: manual do tibia.com (5.3.14) e TibiaWiki "Tibiadrome" (lida em 2026-12-08, rotacao #141).
-- Plano e pendencias: docs/funcionalidades/combate-pvp/tibiadrome.md do OTClient.
-- Registros (alavanca, chamas, eventos, rotacao, comandos): base/scripts/systems/tibiadrome.lua.
-- Monstros: global/monster/tibiadrome/. NPC: global/npc/lorenzo.lua.
-- Banco: migration 65 (players.drome_score, tibiadrome_scores, tibiadrome_rewards).
-- O C++ le a chave "fighting" do KV "tibiadrome" (runas, municao e magias de soul) e
-- "champion-until"/"max-wave" (titulos "Reigning Drome Champion" e "Bringer of Rain").

Tibiadrome = Tibiadrome or {}
local TD = Tibiadrome

----------------------------------------------------------------------------------------------------
-- Regras oficiais (TibiaWiki, 12.70)
----------------------------------------------------------------------------------------------------

TD.MIN_LEVEL = 50
TD.MAX_PLAYERS = 5
TD.WAVE_TIME = 120 -- segundos para vencer a onda
TD.PREPARATION_TIME = 8 -- segundos entre as ondas
TD.COOLDOWN = 60 * 60 -- espera depois de sair da luta
TD.HP_GROWTH = 1.039 -- HP = base * 1.039 ^ onda
TD.START_LEVEL_PENALTY = 5 -- sair da luta, fim de rotacao e pedido ao NPC tiram 5 do nivel de inicio
TD.POINTS_PER_LEVEL = 10 -- drome points = 10 * drome level
TD.ROTA_LENGTH = 14 * 24 * 60 * 60
-- Rotacao #141 comecou no server save de quarta 2026-11-25 (TibiaWiki, lida em 2026-12-08).
TD.ROTA_EPOCH_NUMBER = 141
TD.ROTA_EPOCH_DATE = { year = 2026, month = 11, day = 25 }
TD.MONSTERS_BY_PLAYERS = { 4, 8, 11, 14, 17 }
TD.SEED_INTERVAL_BY_PLAYERS = { 20, 17, 14, 11, 8 } -- Sown Sorrow e Bad Roots
TD.POTIONS_BY_RANK = { { last = 5, count = 3 }, { last = 10, count = 2 }, { last = 20, count = 1 } }
TD.RAFFLE_SHARE = 0.2 -- 20% dos demais participantes
TD.RAFFLE_MAX = 50

-- Suposicoes (nao publicadas): ficam marcadas para conferir no oficial.
TD.DAMAGE_GROWTH = 1.039 -- ASSUMED(12.70): o dano dos monstros cresce como a vida
TD.DOMESTIKION_BUFF = 0.10 -- ASSUMED(12.70): +10% de dano de todos os monstros por Domestikion vivo
TD.MODIFIER_AREA_RADIUS = 1 -- ASSUMED(12.70): raio das explosoes de Going Down With Me e Exploding Corpses
TD.SHARED_RANGE = 2 / 3 -- alcance de Shared XP: menor nivel >= 2/3 do maior

TD.STORAGE_SCOPE = "tibiadrome"

TD.MONSTERS = {
	{ name = "Domestikion", baseHealth = 750, melee = true, support = true },
	{ name = "Hoodinion", baseHealth = 800 },
	{ name = "Mearidion", baseHealth = 850 },
	{ name = "Murmillion", baseHealth = 1100, melee = true },
	{ name = "Scissorion", baseHealth = 950, melee = true },
}
TD.MONSTER_BY_NAME = {}
for _, info in ipairs(TD.MONSTERS) do
	TD.MONSTER_BY_NAME[info.name:lower()] = info
end

-- Os 9 modificadores (TibiaWiki). Dois sao sorteados no inicio de cada rotacao.
TD.MODIFIERS = {
	{ key = "somersault", name = "Somersault", description = "All melee monsters have a 15% chance to teleport to the furthest player." },
	{ key = "goingdown", name = "Going Down With Me", description = "Upon death, monsters trigger an AoE that hits the last hitter and all players around him for 40% of their current HP." },
	{ key = "corpses", name = "Exploding Corpses", description = "Monsters explode in an AoE upon death, hitting all players around them for 25% of their current HP." },
	{ key = "escalated", name = "That Escalated Quickly", description = "Monsters that drop below 25% increase their power as if they were 5 wave levels higher." },
	{ key = "lava", name = "The Floor is Lava", description = "Every 15 seconds 100 random fields will be marked. After 3 seconds they deal damage equal to 60% of the current HP of players standing on them." },
	{ key = "beam", name = "Beam me Up!", description = "Every 15 seconds 100 random fields will be marked. After 3 seconds all players on them will be teleported to a random position in the arena." },
	{ key = "tanked", name = "Tanked Up", description = "Every 15 seconds 100 random fields will be marked. After 3 seconds all players on them will be superdrunk for 10 seconds. While superdrunk, damage taken is increased by 10%." },
	{ key = "sorrow", name = "Sown Sorrow", description = "A seed will spawn regularly. If no player steps on it within 6 seconds it will explode and fear all players for 2 seconds. While feared, damage taken is increased by 15%." },
	{ key = "roots", name = "Bad Roots", description = "A seed will spawn regularly. If no player steps on it within 6 seconds it will explode and root all players for 3 seconds. While rooted, damage taken is increased by 25%." },
}
TD.MODIFIER_BY_KEY = {}
for index, modifier in ipairs(TD.MODIFIERS) do
	modifier.index = index
	TD.MODIFIER_BY_KEY[modifier.key] = modifier
end

TD.FIELD_INTERVAL = 15 -- Lava, Beam e Tanked
TD.FIELD_DELAY = 3
TD.FIELD_COUNT = 100
TD.SEED_TIMEOUT = 6
TD.SOMERSAULT_CHANCE = 15
TD.GOINGDOWN_PERCENT = 40
TD.CORPSES_PERCENT = 25
TD.LAVA_PERCENT = 60
TD.ESCALATED_HEALTH = 25
TD.ESCALATED_WAVES = 5
TD.DEBUFFS = {
	drunk = { duration = 10, damage = 0.10 },
	feared = { duration = 2, damage = 0.15 },
	rooted = { duration = 3, damage = 0.25 },
}

-- Loja de drome points (TibiaWiki): nome falado, item, preco.
TD.SHOP = {
	{ name = "arena badge replica", itemId = 36833, price = 250 },
	{ name = "brown pit demon", itemId = 23489, price = 400 },
	{ name = "green pit demon", itemId = 23490, price = 750 },
	{ name = "blue pit demon", itemId = 23491, price = 1500 },
	{ name = "drome cube", itemId = 36827, price = 2500 },
	{ name = "ogre rowdy doll", itemId = 32944, price = 2500 },
	{ name = "plushie of a domestikion", itemId = 36869, price = 2500 },
	{ name = "plushie of a hoodinion", itemId = 36867, price = 2500 },
	{ name = "plushie of a mearidion", itemId = 36868, price = 2500 },
	{ name = "plushie of a murmillion", itemId = 36865, price = 2500 },
	{ name = "plushie of a scissorion", itemId = 36866, price = 2500 },
	{ name = "retching horror doll", itemId = 32945, price = 2500 },
	{ name = "black pit demon", itemId = 23492, price = 3000 },
	{ name = "sublime tournament accolade", itemId = 31472, price = 5000 },
	{ name = "tournament accolade", itemId = 31470, price = 5000 },
	{ name = "red pit demon", itemId = 23493, price = 6000 },
	{ name = "phant", mountId = 182, price = 8000 },
	{ name = "lion of war", outfits = { 1207, 1206 }, price = 12500 },
}

TD.TITLE_CHAMPION = 33 -- "Reigning Drome Champion" (game.cpp)
TD.TITLE_BRINGER_OF_RAIN = 84 -- "Bringer of Rain": vencer a onda 100

----------------------------------------------------------------------------------------------------
-- Dromes do mapa. So o de Thais esta completo no otservbr.otbm (salao, arena e telhado); os de Edron,
-- Rathleton, Ankrahmun e Kazordoon tem so a entrada. Para ligar outro drome, copiar este bloco.
----------------------------------------------------------------------------------------------------

TD.DROMES = {
	thais = {
		name = "Thais",
		hall = { from = Position(32249, 32201, 11), to = Position(32261, 32208, 11) },
		hallCenter = Position(32256, 32204, 11),
		arena = { from = Position(32240, 32168, 11), to = Position(32271, 32196, 11) },
		arenaStart = Position(32255, 32187, 11),
		lever = Position(32257, 32202, 11), -- criada no boot (o mapa nao tem alavanca)
		npc = { name = "Lorenzo", position = Position(32251, 32207, 11) },
		leaderboard = Position(32260, 32202, 11), -- "arena leaderboard" (23548) ja no mapa
		-- Chamas salao -> arena: so a luta leva para dentro.
		entryFlames = { Position(32255, 32198, 11), Position(32256, 32198, 11) },
		entryFlamesBack = Position(32255, 32201, 11),
		-- Chamas arena -> salao: sair por elas encerra a participacao.
		exitFlames = { Position(32241, 32168, 11), Position(32269, 32168, 11), Position(32241, 32196, 11), Position(32269, 32196, 11) },
	},
}

TD.LEVER_AID = 64110
TD.ENTRY_FLAME_AID = 64111
TD.SEED_AID = 64112
TD.LEADERBOARD_AID = 64113
TD.SEED_ITEM = 647 -- "seeds"
TD.LEVER_ITEM = 2772

----------------------------------------------------------------------------------------------------
-- Regras puras (sem API do jogo)
----------------------------------------------------------------------------------------------------

function TD.monsterHealth(baseHealth, wave)
	return math.max(1, math.floor(baseHealth * TD.HP_GROWTH ^ wave))
end

function TD.monstersForPlayers(count)
	count = math.max(1, math.min(TD.MAX_PLAYERS, count))
	return TD.MONSTERS_BY_PLAYERS[count]
end

function TD.seedInterval(count)
	count = math.max(1, math.min(TD.MAX_PLAYERS, count))
	return TD.SEED_INTERVAL_BY_PLAYERS[count]
end

-- Maior nivel e menor nivel do grupo dentro do alcance de Shared XP.
function TD.levelsInSharedRange(levels)
	local lowest, highest = math.huge, 0
	for _, level in ipairs(levels) do
		lowest = math.min(lowest, level)
		highest = math.max(highest, level)
	end
	return lowest >= math.ceil(highest * TD.SHARED_RANGE)
end

-- Potions por posicao no ranking (1 a 20).
function TD.potionsForRank(rank)
	for _, band in ipairs(TD.POTIONS_BY_RANK) do
		if rank <= band.last then
			return band.count
		end
	end
	return 0
end

function TD.raffleCount(remaining)
	return math.min(TD.RAFFLE_MAX, math.floor(remaining * TD.RAFFLE_SHARE))
end

-- Sorteio sem reposicao, com peso pelo drome level. entries = { {id=..., weight=...}, ... }.
function TD.weightedRaffle(entries, count, random)
	random = random or math.random
	local pool = {}
	for _, entry in ipairs(entries) do
		if entry.weight > 0 then
			pool[#pool + 1] = entry
		end
	end
	local winners = {}
	while #winners < count and #pool > 0 do
		local total = 0
		for _, entry in ipairs(pool) do
			total = total + entry.weight
		end
		local roll = random() * total
		local chosen = #pool
		for index, entry in ipairs(pool) do
			roll = roll - entry.weight
			if roll <= 0 then
				chosen = index
				break
			end
		end
		winners[#winners + 1] = pool[chosen].id
		table.remove(pool, chosen)
	end
	return winners
end

-- Ranking da rotacao: maior drome level; empate pela menor XP ao atingir o nivel.
-- rows = { {id, level, exp}, ... } ja ordenadas. Devolve { {id, rank, points, potions, champion}, ... }.
function TD.computeRewards(rows, random)
	local rewards = {}
	local rest = {}
	for rank, row in ipairs(rows) do
		local reward = {
			id = row.id,
			rank = rank,
			points = TD.POINTS_PER_LEVEL * row.level,
			potions = TD.potionsForRank(rank),
			champion = rank <= 5,
		}
		rewards[#rewards + 1] = reward
		if rank > 20 then
			rest[#rest + 1] = { id = row.id, weight = row.level, reward = reward }
		end
	end
	local winners = TD.weightedRaffle(rest, TD.raffleCount(#rest), random)
	local winnerSet = {}
	for _, id in ipairs(winners) do
		winnerSet[id] = true
	end
	for _, entry in ipairs(rest) do
		if winnerSet[entry.id] then
			entry.reward.potions = 1
		end
	end
	return rewards
end

-- Dois modificadores por rotacao, iguais em todos os mundos: sorteio deterministico pelo numero da rotacao.
function TD.modifiersForRota(rota)
	local seed = (rota * 1103515245 + 12345) % 2147483648
	local first = seed % #TD.MODIFIERS + 1
	seed = (seed * 1103515245 + 12345) % 2147483648
	local second = seed % (#TD.MODIFIERS - 1) + 1
	if second >= first then
		second = second + 1
	end
	return { TD.MODIFIERS[first].key, TD.MODIFIERS[second].key }
end

-- Nivel de inicio depois de passar 'rotas' rotacoes: -5 por rotacao, sem passar de 0.
function TD.startLevelAfterRotas(startLevel, rotas)
	return math.max(0, startLevel - TD.START_LEVEL_PENALTY * math.max(0, rotas))
end

----------------------------------------------------------------------------------------------------
-- Rotacao
----------------------------------------------------------------------------------------------------

local function serverSaveClock()
	local text = configManager.getString(configKeys.GLOBAL_SERVER_SAVE_TIME) or "06:00:00"
	local hour, minute, second = text:match("(%d+):(%d+):?(%d*)")
	return tonumber(hour) or 6, tonumber(minute) or 0, tonumber(second) or 0
end

function TD.rotaEpoch()
	local hour, minute, second = serverSaveClock()
	return os.time({ year = TD.ROTA_EPOCH_DATE.year, month = TD.ROTA_EPOCH_DATE.month, day = TD.ROTA_EPOCH_DATE.day, hour = hour, min = minute, sec = second })
end

local function globalKV()
	return kv.scoped(TD.STORAGE_SCOPE)
end

-- Rotacoes adiantadas pelo comando de GM /drome close (para testar o fechamento).
function TD.rotaOffset()
	return globalKV():get("rota-offset") or 0
end

function TD.currentRota(now)
	now = now or os.time()
	local elapsed = now - TD.rotaEpoch()
	return TD.ROTA_EPOCH_NUMBER + math.floor(elapsed / TD.ROTA_LENGTH) + TD.rotaOffset()
end

-- Fim da rotacao 'rota' (timestamp), sem contar o adiantamento de GM.
function TD.rotaEnd(rota)
	return TD.rotaEpoch() + (rota - TD.ROTA_EPOCH_NUMBER - TD.rotaOffset() + 1) * TD.ROTA_LENGTH
end

function TD.activeModifiers(rota)
	rota = rota or TD.currentRota()
	local forced = globalKV():get("modifiers-" .. rota)
	if type(forced) == "string" and forced ~= "" then
		local keys = {}
		for key in forced:gmatch("[^,]+") do
			if TD.MODIFIER_BY_KEY[key] then
				keys[#keys + 1] = key
			end
		end
		if #keys > 0 then
			return keys
		end
	end
	return TD.modifiersForRota(rota)
end

function TD.hasModifier(fight, key)
	return fight.modifiers[key] == true
end

----------------------------------------------------------------------------------------------------
-- Dados do jogador (KV "tibiadrome")
----------------------------------------------------------------------------------------------------

local function playerKV(player)
	return player:kv():scoped(TD.STORAGE_SCOPE)
end

local function kvNumber(store, key, default)
	local value = store:get(key)
	return tonumber(value) or default or 0
end

-- Aplica as rotacoes que passaram desde o ultimo acesso: drome level volta a 0 e o nivel de inicio cai 5.
function TD.syncPlayer(player)
	local store = playerKV(player)
	local current = TD.currentRota()
	local rota = store:get("rota")
	if rota == nil then
		store:set("rota", current)
		return store
	end
	rota = tonumber(rota) or current
	if rota < current then
		store:set("start-level", TD.startLevelAfterRotas(kvNumber(store, "start-level"), current - rota))
		store:set("drome-level", 0)
		store:set("rota", current)
	end
	return store
end

function TD.getDromeLevel(player)
	return kvNumber(TD.syncPlayer(player), "drome-level")
end

function TD.getStartLevel(player)
	return kvNumber(TD.syncPlayer(player), "start-level")
end

function TD.setStartLevel(player, level)
	TD.syncPlayer(player):set("start-level", math.max(0, math.floor(level)))
end

function TD.lowerStartLevel(player)
	local level = TD.getStartLevel(player)
	if level <= 0 then
		return false, 0
	end
	level = math.max(0, level - TD.START_LEVEL_PENALTY)
	TD.setStartLevel(player, level)
	return true, level
end

function TD.getPoints(player)
	return kvNumber(playerKV(player), "points")
end

function TD.addPoints(player, amount)
	local store = playerKV(player)
	store:set("points", math.max(0, kvNumber(store, "points") + amount))
end

function TD.cooldownLeft(player)
	return math.max(0, kvNumber(playerKV(player), "cooldown") - os.time())
end

function TD.isFighting(player)
	return player and TD.fightByPlayer[player:getGuid()] ~= nil
end

----------------------------------------------------------------------------------------------------
-- Banco
----------------------------------------------------------------------------------------------------

local function recordScore(player, level)
	db.asyncQuery(string.format("INSERT INTO `tibiadrome_scores` (`player_id`, `rota`, `drome_level`, `level_exp`, `reached_at`) VALUES (%d, %d, %d, %d, %d) " .. "ON DUPLICATE KEY UPDATE `drome_level` = VALUES(`drome_level`), `level_exp` = VALUES(`level_exp`), `reached_at` = VALUES(`reached_at`)", player:getGuid(), TD.currentRota(), level, player:getExperience(), os.time()))
end

-- Topo da rotacao (placar do salao).
function TD.topOfRota(rota, limit)
	local list = {}
	local resultId = db.storeQuery(string.format("SELECT `p`.`name`, `s`.`drome_level` FROM `tibiadrome_scores` `s` JOIN `players` `p` ON `p`.`id` = `s`.`player_id` " .. "WHERE `s`.`rota` = %d AND `s`.`drome_level` > 0 ORDER BY `s`.`drome_level` DESC, `s`.`level_exp` ASC LIMIT %d", rota, limit))
	if resultId then
		repeat
			list[#list + 1] = { name = Result.getString(resultId, "name"), level = Result.getNumber(resultId, "drome_level") }
		until not Result.next(resultId)
		Result.free(resultId)
	end
	return list
end

----------------------------------------------------------------------------------------------------
-- Luta
----------------------------------------------------------------------------------------------------

TD.fights = TD.fights or {} -- por drome
TD.fightByPlayer = TD.fightByPlayer or {} -- guid -> fight
TD.monsterFight = TD.monsterFight or {} -- creature id -> fight
TD.nextFightId = TD.nextFightId or 0

local function arenaPositions(drome)
	if drome.arenaPositions then
		return drome.arenaPositions
	end
	local positions = {}
	for x = drome.arena.from.x, drome.arena.to.x do
		for y = drome.arena.from.y, drome.arena.to.y do
			local position = Position(x, y, drome.arena.from.z)
			local tile = Tile(position)
			if tile and tile:getGround() and not tile:hasFlag(TILESTATE_TELEPORT) and not tile:hasFlag(TILESTATE_FLOORCHANGE) and not tile:hasFlag(TILESTATE_BLOCKSOLID) then
				positions[#positions + 1] = position
			end
		end
	end
	drome.arenaPositions = positions
	return positions
end

local function randomArenaPosition(drome, free)
	local positions = arenaPositions(drome)
	if #positions == 0 then
		return nil
	end
	for _ = 1, 30 do
		local position = positions[math.random(#positions)]
		local tile = Tile(position)
		if not free or (tile and tile:getCreatureCount() == 0) then
			return position
		end
	end
	return positions[math.random(#positions)]
end

function TD.isInArena(drome, position)
	return position.z == drome.arena.from.z and position.x >= drome.arena.from.x and position.x <= drome.arena.to.x and position.y >= drome.arena.from.y and position.y <= drome.arena.to.y
end

function TD.isInHall(drome, position)
	return position.z == drome.hall.from.z and position.x >= drome.hall.from.x and position.x <= drome.hall.to.x and position.y >= drome.hall.from.y and position.y <= drome.hall.to.y
end

local function fightPlayers(fight)
	local list = {}
	for guid, entry in pairs(fight.players) do
		local player = Player(entry.id)
		if player then
			list[#list + 1] = player
		end
	end
	return list
end

local function aliveMonsters(fight)
	local list = {}
	for cid in pairs(fight.monsters) do
		local monster = Monster(cid)
		if monster then
			list[#list + 1] = monster
		else
			fight.monsters[cid] = nil
			TD.monsterFight[cid] = nil
		end
	end
	return list
end

local function broadcast(fight, message, messageType)
	for _, player in ipairs(fightPlayers(fight)) do
		player:sendTextMessage(messageType or MESSAGE_EVENT_ADVANCE, message)
	end
end

local function clearArena(fight)
	for _, monster in ipairs(aliveMonsters(fight)) do
		TD.monsterFight[monster:getId()] = nil
		monster:remove()
	end
	fight.monsters = {}
	for _, seed in pairs(fight.seeds) do
		local tile = Tile(seed.position)
		local item = tile and tile:getItemById(TD.SEED_ITEM)
		if item then
			item:remove()
		end
	end
	fight.seeds = {}
end

local PLAYER_EVENTS = { "TibiadromeDamage", "TibiadromeMana", "TibiadromePrepareDeath", "TibiadromeLogout" }

-- Tira o jogador da luta: volta ao salao com a vida e a mana da entrada, 60 min de espera e -5 no nivel de inicio.
function TD.removePlayer(player, reason)
	local guid = player:getGuid()
	local fight = TD.fightByPlayer[guid]
	if not fight then
		return
	end
	local entry = fight.players[guid]
	fight.players[guid] = nil
	TD.fightByPlayer[guid] = nil

	for _, name in ipairs(PLAYER_EVENTS) do
		player:unregisterEvent(name)
	end
	player:removeCondition(CONDITION_DRUNK)
	player:removeCondition(CONDITION_FEARED)
	player:removeCondition(CONDITION_ROOTED)

	local store = playerKV(player)
	store:remove("fighting")
	store:set("cooldown", os.time() + TD.COOLDOWN)
	TD.setStartLevel(player, TD.getStartLevel(player) - TD.START_LEVEL_PENALTY)

	if entry then
		player:addHealth(math.max(1, entry.health) - player:getHealth())
		player:addMana(entry.mana - player:getMana())
	end
	player:teleportTo(fight.drome.hallCenter)
	fight.drome.hallCenter:sendMagicEffect(CONST_ME_TELEPORT)

	local messages = {
		died = "You have been defeated in the Tibiadrome.",
		left = "You have left the Tibiadrome fight.",
		logout = "You have left the Tibiadrome fight.",
		timeout = "The wave was not beaten in time. The fight is over.",
		ended = "The Tibiadrome fight is over.",
	}
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("%s Your drome level is %d and your starting level is %d. You can enter again in 60 minutes.", messages[reason] or messages.ended, TD.getDromeLevel(player), TD.getStartLevel(player)))

	if not next(fight.players) then
		TD.endFight(fight, reason)
	end
end

function TD.endFight(fight, reason)
	if fight.finished then
		return
	end
	fight.finished = true
	for _, player in ipairs(fightPlayers(fight)) do
		TD.removePlayer(player, reason)
	end
	clearArena(fight)
	TD.fights[fight.drome.key] = nil
	logger.info("[Tibiadrome] fight {} in {} ended at wave {} ({})", fight.id, fight.drome.name, fight.wave, reason or "ended")
end

local function spawnWave(fight)
	local drome = fight.drome
	local count = TD.monstersForPlayers(fight.startPlayers)
	for _ = 1, count do
		local info = TD.MONSTERS[math.random(#TD.MONSTERS)]
		local position = randomArenaPosition(drome, true)
		local monster = position and Game.createMonster(info.name, position, false, true)
		if monster then
			local health = TD.monsterHealth(info.baseHealth, fight.wave)
			monster:setMaxHealth(health)
			monster:addHealth(health - monster:getHealth())
			monster:registerEvent("TibiadromeMonsterDeath")
			fight.monsters[monster:getId()] = true
			TD.monsterFight[monster:getId()] = fight
			position:sendMagicEffect(CONST_ME_TELEPORT)
		else
			logger.warn("[Tibiadrome] could not create {} in {}", info.name, drome.name)
		end
	end
end

local function startWave(fight)
	fight.phase = "combat"
	fight.deadline = os.time() + TD.WAVE_TIME
	spawnWave(fight)
	broadcast(fight, string.format("Wave %d! Defeat all creatures within %d seconds.", fight.wave, TD.WAVE_TIME))
end

local function prepareWave(fight)
	fight.phase = "preparation"
	fight.deadline = os.time() + TD.PREPARATION_TIME
	broadcast(fight, string.format("Wave %d starts in %d seconds.", fight.wave, TD.PREPARATION_TIME))
end

-- Onda vencida: drome level e nivel de inicio sobem (drome level = maior onda vencida na rotacao).
local function waveBeaten(fight)
	local wave = fight.wave
	for _, player in ipairs(fightPlayers(fight)) do
		local store = TD.syncPlayer(player)
		local dromeLevel = kvNumber(store, "drome-level")
		if wave > dromeLevel then
			store:set("drome-level", wave)
			db.asyncQuery(string.format("UPDATE `players` SET `drome_score` = `drome_score` + %d WHERE `id` = %d", wave - dromeLevel, player:getGuid()))
			recordScore(player, wave)
		end
		if wave > kvNumber(store, "start-level") then
			store:set("start-level", wave)
		end
		if wave > kvNumber(store, "max-wave") then
			store:set("max-wave", wave)
		end
		if wave >= 100 then
			player:addTitle(TD.TITLE_BRINGER_OF_RAIN)
		end
	end
	broadcast(fight, string.format("Wave %d beaten!", wave))
	fight.wave = wave + 1
	prepareWave(fight)
end

----------------------------------------------------------------------------------------------------
-- Modificadores com tempo (campos marcados e sementes)
----------------------------------------------------------------------------------------------------

local FIELD_EFFECTS = { lava = CONST_ME_HITBYFIRE, beam = CONST_ME_ENERGYAREA, tanked = CONST_ME_BUBBLES }

local function markFields(fight, key)
	local positions = {}
	local all = arenaPositions(fight.drome)
	for _ = 1, math.min(TD.FIELD_COUNT, #all) do
		positions[#positions + 1] = all[math.random(#all)]
	end
	fight.marks[#fight.marks + 1] = { key = key, positions = positions, fireAt = os.time() + TD.FIELD_DELAY }
end

local function addDebuff(fight, player, kind)
	local entry = fight.players[player:getGuid()]
	if not entry then
		return
	end
	local debuff = TD.DEBUFFS[kind]
	entry.debuffs[kind] = os.time() + debuff.duration
	local conditionType = ({ drunk = CONDITION_DRUNK, feared = CONDITION_FEARED, rooted = CONDITION_ROOTED })[kind]
	local condition = Condition(conditionType)
	condition:setParameter(CONDITION_PARAM_TICKS, debuff.duration * 1000)
	player:addCondition(condition)
end

local function fireMark(fight, mark)
	local marked = {}
	for _, position in ipairs(mark.positions) do
		marked[position.x .. ":" .. position.y] = true
	end
	for _, player in ipairs(fightPlayers(fight)) do
		local position = player:getPosition()
		if marked[position.x .. ":" .. position.y] then
			if mark.key == "lava" then
				local damage = math.floor(player:getHealth() * TD.LAVA_PERCENT / 100)
				player:addHealth(-damage)
				position:sendMagicEffect(CONST_ME_FIREAREA)
			elseif mark.key == "beam" then
				local destination = randomArenaPosition(fight.drome, true)
				if destination then
					position:sendMagicEffect(CONST_ME_TELEPORT)
					player:teleportTo(destination)
					destination:sendMagicEffect(CONST_ME_TELEPORT)
				end
			elseif mark.key == "tanked" then
				addDebuff(fight, player, "drunk")
				position:sendMagicEffect(CONST_ME_BUBBLES)
			end
		end
	end
end

local function spawnSeed(fight, key)
	local position = randomArenaPosition(fight.drome, true)
	if not position then
		return
	end
	local item = Game.createItem(TD.SEED_ITEM, 1, position)
	if not item then
		return
	end
	item:setActionId(TD.SEED_AID)
	fight.seeds[position.x .. ":" .. position.y] = { key = key, position = position, explodeAt = os.time() + TD.SEED_TIMEOUT }
	position:sendMagicEffect(CONST_ME_SMALLPLANTS)
end

local function explodeSeed(fight, seed)
	local tile = Tile(seed.position)
	local item = tile and tile:getItemById(TD.SEED_ITEM)
	if item then
		item:remove()
	end
	seed.position:sendMagicEffect(CONST_ME_GROUNDSHAKER)
	for _, player in ipairs(fightPlayers(fight)) do
		if seed.key == "sorrow" then
			addDebuff(fight, player, "feared")
			player:getPosition():sendMagicEffect(CONST_ME_BLUE_GHOST)
		else
			addDebuff(fight, player, "rooted")
			player:getPosition():sendMagicEffect(CONST_ME_ROOTS)
		end
	end
end

-- Jogador pisou na semente: ela some sem explodir.
function TD.onSeedStep(player, position)
	local fight = TD.fightByPlayer[player:getGuid()]
	if not fight then
		return
	end
	local index = position.x .. ":" .. position.y
	if fight.seeds[index] then
		fight.seeds[index] = nil
		local tile = Tile(position)
		local item = tile and tile:getItemById(TD.SEED_ITEM)
		if item then
			item:remove()
		end
		position:sendMagicEffect(CONST_ME_POFF)
	end
end

local function tickModifiers(fight, now)
	if fight.phase ~= "combat" then
		return
	end
	-- marcas visiveis por 3 s; depois o efeito
	for index = #fight.marks, 1, -1 do
		local mark = fight.marks[index]
		if now >= mark.fireAt then
			fireMark(fight, mark)
			table.remove(fight.marks, index)
		else
			for _, position in ipairs(mark.positions) do
				position:sendMagicEffect(FIELD_EFFECTS[mark.key] or CONST_ME_MAGIC_RED)
			end
		end
	end
	for _, key in ipairs({ "lava", "beam", "tanked" }) do
		if TD.hasModifier(fight, key) and now >= (fight.nextField[key] or 0) then
			fight.nextField[key] = now + TD.FIELD_INTERVAL
			markFields(fight, key)
		end
	end
	for _, key in ipairs({ "sorrow", "roots" }) do
		if TD.hasModifier(fight, key) and now >= (fight.nextSeed[key] or 0) then
			fight.nextSeed[key] = now + TD.seedInterval(fight.startPlayers)
			spawnSeed(fight, key)
		end
	end
	for index, seed in pairs(fight.seeds) do
		if now >= seed.explodeAt then
			fight.seeds[index] = nil
			explodeSeed(fight, seed)
		end
	end
end

local function tick(fightId, dromeKey)
	local fight = TD.fights[dromeKey]
	if not fight or fight.id ~= fightId or fight.finished then
		return
	end
	local now = os.time()
	if fight.phase == "preparation" then
		if now >= fight.deadline then
			-- novos campos e sementes contam a partir do inicio da onda
			fight.nextField = { lava = now + TD.FIELD_INTERVAL, beam = now + TD.FIELD_INTERVAL, tanked = now + TD.FIELD_INTERVAL }
			fight.nextSeed = { sorrow = now + TD.seedInterval(fight.startPlayers), roots = now + TD.seedInterval(fight.startPlayers) }
			fight.marks = {}
			startWave(fight)
		end
	elseif fight.phase == "combat" then
		if #aliveMonsters(fight) == 0 then
			clearArena(fight)
			fight.marks = {}
			waveBeaten(fight)
		elseif now >= fight.deadline then
			TD.endFight(fight, "timeout")
			return
		else
			-- monstro que saiu da arena (chama de saida) volta para dentro
			for _, monster in ipairs(aliveMonsters(fight)) do
				if not TD.isInArena(fight.drome, monster:getPosition()) then
					local position = randomArenaPosition(fight.drome, true)
					if position then
						monster:teleportTo(position)
					end
				end
			end
			tickModifiers(fight, now)
		end
	end
	addEvent(tick, 1000, fightId, dromeKey)
end

----------------------------------------------------------------------------------------------------
-- Entrada pela alavanca
----------------------------------------------------------------------------------------------------

-- Quem entra: o jogador sozinho, ou os membros do grupo que estao no salao (o lider usa a alavanca).
function TD.collectGroup(player, drome)
	local party = player:getParty()
	if not party then
		return { player }
	end
	if party:getLeader():getId() ~= player:getId() then
		return nil, "Only the leader of your party can start a Tibiadrome fight."
	end
	local group = {}
	local members = party:getMembers() or {}
	table.insert(members, 1, party:getLeader())
	for _, member in ipairs(members) do
		if TD.isInHall(drome, member:getPosition()) then
			group[#group + 1] = member
		end
	end
	return group
end

function TD.checkGroup(group)
	if #group > TD.MAX_PLAYERS then
		return false, string.format("At most %d players can fight in the Tibiadrome at the same time.", TD.MAX_PLAYERS)
	end
	local levels = {}
	for _, member in ipairs(group) do
		if member:getLevel() < TD.MIN_LEVEL then
			return false, string.format("%s needs at least level %d to fight in the Tibiadrome.", member:getName(), TD.MIN_LEVEL)
		end
		if not member:isPremium() then
			return false, string.format("%s needs a Premium account to fight in the Tibiadrome.", member:getName())
		end
		if TD.isFighting(member) then
			return false, string.format("%s is already fighting in the Tibiadrome.", member:getName())
		end
		local left = TD.cooldownLeft(member)
		if left > 0 then
			return false, string.format("%s has to wait %d more minutes before entering the Tibiadrome again.", member:getName(), math.ceil(left / 60))
		end
		levels[#levels + 1] = member:getLevel()
	end
	if not TD.levelsInSharedRange(levels) then
		return false, "All participants must be within the level range of a shared experience party."
	end
	return true
end

function TD.startFight(player, dromeKey)
	local drome = TD.DROMES[dromeKey]
	if not drome then
		return false
	end
	if TD.fights[dromeKey] then
		player:sendCancelMessage("There is already a group fighting in this Tibiadrome.")
		return false
	end
	local group, groupError = TD.collectGroup(player, drome)
	if not group then
		player:sendCancelMessage(groupError)
		return false
	end
	local ok, checkError = TD.checkGroup(group)
	if not ok then
		player:sendCancelMessage(checkError)
		return false
	end

	-- O grupo comeca pelo menor nivel de inicio.
	local startLevel = math.huge
	for _, member in ipairs(group) do
		startLevel = math.min(startLevel, TD.getStartLevel(member))
	end

	TD.nextFightId = TD.nextFightId + 1
	local rota = TD.currentRota()
	local fight = {
		id = TD.nextFightId,
		drome = drome,
		rota = rota,
		players = {},
		monsters = {},
		seeds = {},
		marks = {},
		nextField = {},
		nextSeed = {},
		modifiers = {},
		wave = startLevel + 1,
		startPlayers = #group,
	}
	for _, key in ipairs(TD.activeModifiers(rota)) do
		fight.modifiers[key] = true
	end
	TD.fights[dromeKey] = fight

	local modifierNames = {}
	for _, key in ipairs(TD.activeModifiers(rota)) do
		modifierNames[#modifierNames + 1] = TD.MODIFIER_BY_KEY[key].name
	end

	for _, member in ipairs(group) do
		local guid = member:getGuid()
		fight.players[guid] = { id = member:getId(), health = member:getHealth(), mana = member:getMana(), debuffs = {} }
		TD.fightByPlayer[guid] = fight
		playerKV(member):set("fighting", 1)
		for _, name in ipairs(PLAYER_EVENTS) do
			member:registerEvent(name)
		end
		member:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
		local position = member:getClosestFreePosition(drome.arenaStart, 3, false)
		member:teleportTo(position and position.x ~= 0 and position or drome.arenaStart)
		member:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
		member:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("Welcome to the Tibiadrome! Starting at wave %d. Active modifiers: %s.", fight.wave, table.concat(modifierNames, ", ")))
	end

	logger.info("[Tibiadrome] fight {} in {}: {} player(s), wave {}", fight.id, drome.name, #group, fight.wave)
	prepareWave(fight)
	addEvent(tick, 1000, fight.id, dromeKey)
	return true
end

----------------------------------------------------------------------------------------------------
-- Dano dentro da arena (onHealthChange e onManaChange dos lutadores)
----------------------------------------------------------------------------------------------------

local function damageFactor(fight, victim, attacker)
	local factor = 1
	local monster = attacker and attacker:getMonster()
	if monster and TD.monsterFight[monster:getId()] == fight then
		local wave = fight.wave
		if TD.hasModifier(fight, "escalated") and monster:getHealth() * 100 < monster:getMaxHealth() * TD.ESCALATED_HEALTH then
			wave = wave + TD.ESCALATED_WAVES
		end
		factor = TD.DAMAGE_GROWTH ^ wave
		local domestikions = 0
		for _, other in ipairs(aliveMonsters(fight)) do
			if other:getName():lower() == "domestikion" then
				domestikions = domestikions + 1
			end
		end
		factor = factor * (1 + TD.DOMESTIKION_BUFF * domestikions)
	end
	local entry = fight.players[victim:getGuid()]
	if entry then
		local now = os.time()
		for kind, untilTime in pairs(entry.debuffs) do
			if untilTime > now then
				factor = factor * (1 + TD.DEBUFFS[kind].damage)
			end
		end
	end
	return factor
end

local function isDamage(combatType)
	return combatType ~= COMBAT_HEALING and combatType ~= COMBAT_NONE
end

function TD.scaleDamage(victim, attacker, value, combatType)
	local player = victim and victim:getPlayer()
	if not player or value == 0 or not isDamage(combatType) then
		return value
	end
	local fight = TD.fightByPlayer[player:getGuid()]
	if not fight then
		return value
	end
	-- sem PvP dentro do drome
	local master = attacker and attacker:getMaster()
	if attacker and (attacker:getPlayer() or (master and master:getPlayer())) then
		return 0
	end
	return math.floor(value * damageFactor(fight, player, attacker))
end

-- Somersault: golpe corpo a corpo de monstro do drome pode leva-lo ao jogador mais distante.
function TD.onMonsterMelee(victim, attacker, origin)
	local monster = attacker and attacker:getMonster()
	if not monster or origin ~= ORIGIN_MELEE then
		return
	end
	local fight = TD.monsterFight[monster:getId()]
	if not fight or not TD.hasModifier(fight, "somersault") then
		return
	end
	local info = TD.MONSTER_BY_NAME[monster:getName():lower()]
	if not info or not info.melee or math.random(100) > TD.SOMERSAULT_CHANCE then
		return
	end
	local farthest, distance = nil, -1
	local from = monster:getPosition()
	for _, player in ipairs(fightPlayers(fight)) do
		local d = from:getDistance(player:getPosition())
		if d > distance then
			farthest, distance = player, d
		end
	end
	if farthest and distance > 1 then
		local destination = monster:getClosestFreePosition(farthest:getPosition(), 1, false)
		if destination and destination.x ~= 0 then
			from:sendMagicEffect(CONST_ME_TELEPORT)
			monster:teleportTo(destination)
			destination:sendMagicEffect(CONST_ME_TELEPORT)
		end
	end
end

local function percentAround(fight, center, percent, effect)
	for _, player in ipairs(fightPlayers(fight)) do
		local position = player:getPosition()
		if position.z == center.z and math.abs(position.x - center.x) <= TD.MODIFIER_AREA_RADIUS and math.abs(position.y - center.y) <= TD.MODIFIER_AREA_RADIUS then
			player:addHealth(-math.floor(player:getHealth() * percent / 100))
			position:sendMagicEffect(effect)
		end
	end
end

-- Morte de monstro do drome: Going Down With Me e Exploding Corpses.
function TD.onMonsterDeath(monster, killer)
	local fight = TD.monsterFight[monster:getId()]
	TD.monsterFight[monster:getId()] = nil
	if not fight then
		return
	end
	fight.monsters[monster:getId()] = nil
	local position = monster:getPosition()
	if TD.hasModifier(fight, "corpses") then
		position:sendMagicEffect(CONST_ME_EXPLOSIONAREA)
		percentAround(fight, position, TD.CORPSES_PERCENT, CONST_ME_EXPLOSIONHIT)
	end
	if TD.hasModifier(fight, "goingdown") and killer then
		local player = killer:getPlayer() or (killer:getMaster() and killer:getMaster():getPlayer())
		if player and fight.players[player:getGuid()] then
			player:getPosition():sendMagicEffect(CONST_ME_MORTAREA)
			percentAround(fight, player:getPosition(), TD.GOINGDOWN_PERCENT, CONST_ME_MORTAREA)
		end
	end
end

----------------------------------------------------------------------------------------------------
-- Fim da rotacao: pontos, poções e titulo
----------------------------------------------------------------------------------------------------

local function concoctionIds()
	local ids = {}
	for _, id in pairs(Concoction and Concoction.Ids or {}) do
		if id then
			ids[#ids + 1] = id
		end
	end
	return ids
end

-- Entrega o que estiver pendente (ao logar ou logo depois do fechamento, se estiver online).
function TD.claimRewards(player)
	local resultId = db.storeQuery(string.format("SELECT `rota`, `rank`, `points`, `potions`, `champion` FROM `tibiadrome_rewards` WHERE `player_id` = %d AND `claimed` = 0", player:getGuid()))
	if not resultId then
		return
	end
	local rewards = {}
	repeat
		rewards[#rewards + 1] = {
			rota = Result.getNumber(resultId, "rota"),
			rank = Result.getNumber(resultId, "rank"),
			points = Result.getNumber(resultId, "points"),
			potions = Result.getNumber(resultId, "potions"),
			champion = Result.getNumber(resultId, "champion") == 1,
		}
	until not Result.next(resultId)
	Result.free(resultId)

	local potionIds = concoctionIds()
	local store = playerKV(player)
	for _, reward in ipairs(rewards) do
		db.query(string.format("UPDATE `tibiadrome_rewards` SET `claimed` = 1 WHERE `player_id` = %d AND `rota` = %d", player:getGuid(), reward.rota))
		TD.addPoints(player, reward.points)
		local given = 0
		local inbox = player:getStoreInbox()
		for _ = 1, reward.potions do
			if #potionIds > 0 and inbox then
				local item = inbox:addItem(potionIds[math.random(#potionIds)], 1)
				if item then
					given = given + 1
				end
			end
		end
		if reward.champion then
			-- titulo ate o fim da rotacao seguinte
			store:set("champion-until", TD.rotaEnd(reward.rota + 1))
			player:addTitle(TD.TITLE_CHAMPION)
		end
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("Tibiadrome rotation #%d is over. You ranked %d and received %d drome points%s%s.", reward.rota, reward.rank, reward.points, given > 0 and string.format(" and %d potion(s) in your store inbox", given) or "", reward.champion and ", and the title Reigning Drome Champion" or ""))
	end
end

-- Fecha a rotacao 'rota': calcula o ranking e grava os premios.
function TD.closeRota(rota)
	local rows = {}
	local resultId = db.storeQuery(string.format("SELECT `player_id`, `drome_level`, `level_exp` FROM `tibiadrome_scores` WHERE `rota` = %d AND `drome_level` > 0 ORDER BY `drome_level` DESC, `level_exp` ASC, `reached_at` ASC", rota))
	if resultId then
		repeat
			rows[#rows + 1] = { id = Result.getNumber(resultId, "player_id"), level = Result.getNumber(resultId, "drome_level"), exp = Result.getNumber(resultId, "level_exp") }
		until not Result.next(resultId)
		Result.free(resultId)
	end
	local rewards = TD.computeRewards(rows)
	for _, reward in ipairs(rewards) do
		db.query(string.format("INSERT IGNORE INTO `tibiadrome_rewards` (`player_id`, `rota`, `rank`, `points`, `potions`, `champion`) VALUES (%d, %d, %d, %d, %d, %d)", reward.id, rota, reward.rank, reward.points, reward.potions, reward.champion and 1 or 0))
	end
	globalKV():set("processed-rota", rota)
	logger.info("[Tibiadrome] rotation #{} closed: {} participant(s)", rota, #rewards)
	for _, player in ipairs(Game.getPlayers()) do
		TD.claimRewards(player)
		TD.syncPlayer(player)
	end
end

-- Chamado no boot e a cada minuto: fecha as rotacoes que terminaram e ainda nao foram processadas.
function TD.checkRota()
	local current = TD.currentRota()
	local processed = globalKV():get("processed-rota")
	if processed == nil then
		globalKV():set("processed-rota", current - 1)
		return
	end
	processed = tonumber(processed) or (current - 1)
	for rota = processed + 1, current - 1 do
		TD.closeRota(rota)
	end
end

-- Para o comando de GM: adianta uma rotacao e fecha a atual.
function TD.forceCloseRota()
	local rota = TD.currentRota()
	globalKV():set("rota-offset", TD.rotaOffset() + 1)
	TD.checkRota()
	return rota
end
