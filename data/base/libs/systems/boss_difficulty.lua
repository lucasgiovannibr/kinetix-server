-- Boss Difficulty System (Scalable Difficulty Mode), origem: Summer Update 2026 (15.30.a30dad).
-- Regras e fontes: docs/guia/24-dificuldade-de-boss.md do OTClient.
--
-- Este arquivo guarda a regra do jogo sem depender do protocolo: a janela do cliente (0x2F/0xC2) e o comando de teste
-- chamam as mesmas funcoes (select, resolveLevel). Itens marcados ASSUMED nao constam nas fontes lidas.

BossDifficulty = BossDifficulty or {}

local BD = BossDifficulty

BD.MIN_LEVEL = 0
BD.DEFAULT_LEVEL = 1
BD.MAX_LEVEL = 30 -- ASSUMED: o wiki lista 0 a 30; so ate 25 (Mimar Haffar), 15 (Maior Domus), 28 (Phosphorus) esta verificado.
BD.UNLOCK_STEP = 3 -- vencer o nivel N libera ate N+3 (noticia da CipSoft, 2026-06-18)
BD.KV_SCOPE = "boss-difficulty"
BD.COMBAT_AGONY = rawget(_G, "COMBAT_AGONYDAMAGE") or 12

-- ASSUMED: vencer no nivel 0 (aprendizado) nao libera nada, pois nao da progresso.
BD.LEARNING_UNLOCKS = false
-- ASSUMED: o progresso e por boss (raceId), nao compartilhado entre bosses.
BD.SHARED_PROGRESS = false
-- ASSUMED: o nivel 0 tambem consome o tempo de espera do boss.
BD.LEARNING_USES_COOLDOWN = true

-- Estado em memoria (nao persiste).
BD.fights = {} -- [playerId] = fight
BD.bossFights = {} -- [monsterId] = fight
BD.selection = {} -- [leaderGuid .. ":" .. bossKey] = level
-- Nivel da luta por id do boss. Fica depois da morte para o bau de recompensa (scripts/systems/reward_chest.lua), que pode
-- rodar depois do BossLeverOnDeath; sai quando o bau le o valor ou alguns segundos depois da morte.
BD.monsterLevels = {} -- [monsterId] = level
BD.MONSTER_LEVEL_KEEP = 10000 -- ms
-- Intervalo da vigia da luta: registra os summons novos dos jogadores e aplica o HP aos monstros que surgem na sala.
BD.WATCH_INTERVAL = 1000 -- ms
-- Mensagens. A noticia (2026-06-18) diz so "server log message confirming the chosen difficulty": texto e tipo exatos
-- desconhecidos (P5). MESSAGE_EVENT_ADVANCE aparece no centro da tela e no Server Log. ASSUMED(15.30) nos dois textos.
BD.MSG_TYPE = MESSAGE_EVENT_ADVANCE
BD.MSG_FIGHT_START = "The fight against %s starts on difficulty %d."
-- Aviso de nivel liberado: sem fonte oficial (A6); nil desliga.
BD.MSG_UNLOCKED = "You unlocked difficulty %d against %s."
-- Ids dos titulos em src/game/game.cpp (Title 94 a 99). ASSUMED(15.30): ids oficiais desconhecidos (P9).
BD.TITLE_IDS = {
	["Lamp Breaker"] = 94,
	["Djinn Dominator"] = 95,
	["Pit Fighter"] = 96,
	["Armor Breaker"] = 97,
	["Light Reaver"] = 98,
	["Eclipse Bringer"] = 99,
}
-- Highscore Phosphorus Record (categoria 18): maior dificuldade de uma vitoria contra o end boss.
BD.RECORD_BOSS = "phosphorus"
BD.RECORD_COLUMN = "phosphorus_record"

----------------------------------------------------------------------------------------------------
-- Regras puras (sem API do jogo)
----------------------------------------------------------------------------------------------------

---@param level number
---@return number
function BD.clampLevel(level)
	level = math.floor(tonumber(level) or BD.DEFAULT_LEVEL)
	if level < BD.MIN_LEVEL then
		return BD.MIN_LEVEL
	end
	if level > BD.MAX_LEVEL then
		return BD.MAX_LEVEL
	end
	return level
end

--- Modificadores do nivel (Fandom, Boss Difficulty System, lido em 2026-12-04).
--- Nivel 0: -50% de dano recebido, sem loot e sem Bosstiary.
--- Nivel 1: sem mudanca. Nivel n >= 2: dano +10% x (n-1), HP +5% x (n-1), loot +2% x (n-1).
---@param level number
---@return table
function BD.modifiers(level)
	level = BD.clampLevel(level)
	if level == 0 then
		return { level = 0, damageTaken = -50, hp = 0, loot = 0, noLoot = true, noBosstiary = true }
	end
	local n = level - 1
	return { level = level, damageTaken = 10 * n, hp = 5 * n, loot = 2 * n, noLoot = false, noBosstiary = false }
end

---@param level number
---@return number
function BD.damageMultiplier(level)
	return 1 + BD.modifiers(level).damageTaken / 100
end

---@param level number
---@return number
function BD.hpMultiplier(level)
	return 1 + BD.modifiers(level).hp / 100
end

--- Maior dificuldade liberada, dado o maior nivel ja vencido (0 = nunca venceu).
---@param cleared number
---@return number
function BD.unlockedFromCleared(cleared)
	cleared = tonumber(cleared) or 0
	if cleared <= 0 then
		return BD.DEFAULT_LEVEL
	end
	local unlocked = cleared + BD.UNLOCK_STEP
	if unlocked > BD.MAX_LEVEL then
		unlocked = BD.MAX_LEVEL
	end
	return unlocked
end

--- Teto do grupo: o menor teto pessoal entre os jogadores.
---@param caps number[]
---@return number
function BD.groupCapFromCaps(caps)
	local cap = BD.MAX_LEVEL
	for _, value in ipairs(caps) do
		if value < cap then
			cap = value
		end
	end
	if #caps == 0 then
		return BD.DEFAULT_LEVEL
	end
	return cap
end

--- Valor pedido pelo lider -> valor aplicado (volta ao maximo permitido, como na janela oficial).
---@param requested number
---@param cap number
---@return number
function BD.clampToCap(requested, cap)
	local level = BD.clampLevel(requested)
	if level > cap then
		return cap
	end
	return level
end

----------------------------------------------------------------------------------------------------
-- Persistencia (KV por personagem)
----------------------------------------------------------------------------------------------------

local function progressKey(raceId)
	if BD.SHARED_PROGRESS then
		return "cleared.all"
	end
	return "cleared." .. tostring(raceId)
end

---@param player Player
---@param raceId number
---@return number
function BD.getCleared(player, raceId)
	local value = player:kv():scoped(BD.KV_SCOPE):get(progressKey(raceId))
	return tonumber(value) or 0
end

---@param player Player
---@param raceId number
---@return number
function BD.getUnlocked(player, raceId)
	return BD.unlockedFromCleared(BD.getCleared(player, raceId))
end

--- Registra a vitoria e devolve o novo maior nivel liberado.
---@param player Player
---@param raceId number
---@param level number
---@return number
function BD.registerVictory(player, raceId, level)
	level = BD.clampLevel(level)
	if level == 0 and not BD.LEARNING_UNLOCKS then
		return BD.getUnlocked(player, raceId)
	end
	local scope = player:kv():scoped(BD.KV_SCOPE)
	local key = progressKey(raceId)
	if level > (tonumber(scope:get(key)) or 0) then
		scope:set(key, level)
	end
	-- Phosphorus Record: maior dificuldade de uma unica vitoria (por boss).
	local recordKey = "record." .. tostring(raceId)
	if level > (tonumber(scope:get(recordKey)) or 0) then
		scope:set(recordKey, level)
	end
	return BD.getUnlocked(player, raceId)
end

---@param player Player
---@param raceId number
---@return number
function BD.getRecord(player, raceId)
	return tonumber(player:kv():scoped(BD.KV_SCOPE):get("record." .. tostring(raceId))) or 0
end

----------------------------------------------------------------------------------------------------
-- Loot e pity (Current Bad Luck Drop Bonus)
----------------------------------------------------------------------------------------------------

-- "% more loot": ASSUMED(15.30) que multiplica a chance de cada item (P12), pelo lootFactor do bau de recompensa.
---@param level number
---@return number
function BD.lootFactor(level)
	return 1 + BD.modifiers(level).loot / 100
end

-- Pity. Regra oficial (noticia de 2026-06-18): sobe a cada vitoria sem peca Moonsilver e volta ao inicio ao receber uma.
-- Os numeros nao foram publicados (P3): valores ASSUMED(15.30). O print oficial mostra 75% em quem liberou ate o nivel 6
-- (provavelmente 3 vitorias), dai 25 por vitoria. Bonus de X% = chance x (1 + X/100) (TibiaQA, sem fonte oficial).
BD.PITY_START = 0 -- ASSUMED(15.30)
BD.PITY_STEP = 25 -- ASSUMED(15.30), pontos percentuais por vitoria sem peca
BD.PITY_MAX = nil -- ASSUMED(15.30): sem teto conhecido
BD.pityItems = {} -- [raceId] = { [itemId] = true } pecas Moonsilver de cada boss
BD.pityFirstDropOnly = {} -- [raceId] = true: pity so ate o 1o drop (Banner's Nemesis, 15.40, Fandom)

--- Liga o pity a um boss. Sem itens registrados o boss nao tem pity (as pecas Moonsilver nao existem no Canary).
---@param raceId number
---@param itemIds number[]
---@param firstDropOnly boolean|nil
function BD.registerPityItems(raceId, itemIds, firstDropOnly)
	local set = {}
	for _, itemId in ipairs(itemIds) do
		set[itemId] = true
	end
	BD.pityItems[raceId] = set
	BD.pityFirstDropOnly[raceId] = firstDropOnly or nil
end

---@param raceId number
---@return boolean
function BD.hasPity(raceId)
	return BD.pityItems[raceId] ~= nil and next(BD.pityItems[raceId]) ~= nil
end

--- Bonus atual em pontos percentuais (0 se o boss nao tem pity ou se ja acabou, no caso do 1o drop).
---@param player Player
---@param raceId number
---@return number
function BD.getPity(player, raceId)
	if not BD.hasPity(raceId) then
		return 0
	end
	local scope = player:kv():scoped(BD.KV_SCOPE)
	if scope:get("pity-done." .. tostring(raceId)) then
		return 0
	end
	return tonumber(scope:get("pity." .. tostring(raceId))) or BD.PITY_START
end

--- Fator de chance por item para o sorteio (nil quando nao ha bonus).
---@param player Player
---@param raceId number
---@return table<number, number>|nil
function BD.pityItemFactors(player, raceId)
	local pity = BD.getPity(player, raceId)
	if pity <= 0 then
		return nil
	end
	local factors = {}
	for itemId in pairs(BD.pityItems[raceId]) do
		factors[itemId] = 1 + pity / 100
	end
	return factors
end

--- O loot sorteado (itemId -> { count }) tem uma peca do pity?
---@param raceId number
---@param loot table
---@return boolean
function BD.lootHasPityItem(raceId, loot)
	local set = BD.pityItems[raceId]
	if not set then
		return false
	end
	for itemId, entry in pairs(loot or {}) do
		if set[itemId] and (entry.count or 0) > 0 then
			return true
		end
	end
	return false
end

--- Depois do sorteio de uma vitoria: zera ao receber uma peca, senao sobe um passo.
---@param player Player
---@param raceId number
---@param gotPiece boolean
function BD.applyPityResult(player, raceId, gotPiece)
	if not BD.hasPity(raceId) then
		return
	end
	local scope = player:kv():scoped(BD.KV_SCOPE)
	local key = "pity." .. tostring(raceId)
	if scope:get("pity-done." .. tostring(raceId)) then
		return
	end
	if gotPiece then
		scope:set(key, BD.PITY_START)
		if BD.pityFirstDropOnly[raceId] then
			scope:set("pity-done." .. tostring(raceId), true)
		end
		return
	end
	local value = (tonumber(scope:get(key)) or BD.PITY_START) + BD.PITY_STEP
	if BD.PITY_MAX and value > BD.PITY_MAX then
		value = BD.PITY_MAX
	end
	scope:set(key, value)
end

----------------------------------------------------------------------------------------------------
-- Selecao (o lider escolhe; o teto vem do grupo)
----------------------------------------------------------------------------------------------------

---@param players Player[]
---@param raceId number
---@return number
function BD.groupCap(players, raceId)
	local caps = {}
	for _, p in ipairs(players) do
		caps[#caps + 1] = BD.getUnlocked(p, raceId)
	end
	return BD.groupCapFromCaps(caps)
end

local function selectionKey(leader, bossKey)
	return tostring(leader:getGuid()) .. ":" .. tostring(bossKey)
end

--- Guarda o pedido do lider (a janela oficial ou o comando de teste chamam isto).
---@param leader Player
---@param bossKey string
---@param level number
function BD.select(leader, bossKey, level)
	BD.selection[selectionKey(leader, bossKey)] = BD.clampLevel(level)
end

--- Nivel aplicado: o pedido do lider (ou o padrao 1), limitado ao teto do grupo.
---@param leader Player
---@param bossKey string
---@param players Player[]
---@param raceId number
---@return number level, number cap
function BD.resolveLevel(leader, bossKey, players, raceId)
	local cap = BD.groupCap(players, raceId)
	local requested = BD.selection[selectionKey(leader, bossKey)] or BD.DEFAULT_LEVEL
	return BD.clampToCap(requested, cap), cap
end

---@param leader Player
---@param bossKey string
function BD.clearSelection(leader, bossKey)
	BD.selection[selectionKey(leader, bossKey)] = nil
end

----------------------------------------------------------------------------------------------------
-- Luta
----------------------------------------------------------------------------------------------------

--- Aumenta a vida maxima mantendo a proporcao da vida atual (um monstro ferido continua ferido).
---@param monster Monster
---@param multiplier number
function BD.scaleMonsterHealth(monster, multiplier)
	local oldMax = monster:getMaxHealth()
	if oldMax <= 0 or multiplier == 1 then
		return
	end
	local health = monster:getHealth()
	local newMax = math.floor(oldMax * multiplier + 0.5)
	monster:setMaxHealth(newMax)
	monster:setHealth(math.max(1, math.floor(health * newMax / oldMax + 0.5)))
end

---@param creature Creature
---@return boolean
local function isPlayerSide(creature)
	if creature:isPlayer() then
		return true
	end
	local master = creature:getMaster()
	return master ~= nil and master:isPlayer()
end

--- A criatura esta na zona da luta? (sem zona conhecida: nao)
---@param fight table
---@param creature Creature
---@return boolean
function BD.inFightZone(fight, creature)
	if not fight.zoneName then
		return false
	end
	for _, zone in ipairs(creature:getZones() or {}) do
		if zone:getName() == fight.zoneName then
			return true
		end
	end
	return false
end

--- Vigia da luta (a cada BD.WATCH_INTERVAL): "characters and their summons" recebem mais dano (F7) e os monstros
--- que surgem na sala durante a luta tambem ganham HP (F8; o texto oficial fala em "monsters"). Recebe o id do boss,
--- nao a tabela, porque o addEvent do Canary reclama de argumento com userdata.
---@param monsterId number
function BD.watchFight(monsterId)
	local fight = BD.bossFights[monsterId]
	if not fight or fight.ended then
		return
	end
	for playerId in pairs(fight.playerIds) do
		local player = Player(playerId)
		if player then
			for _, summon in ipairs(player:getSummons() or {}) do
				local summonId = summon:getId()
				if not fight.summonIds[summonId] then
					fight.summonIds[summonId] = true
					summon:registerEvent("BossDifficultyDamage")
				end
			end
		end
	end
	if fight.zoneName and fight.mods.hp ~= 0 then
		local zone = Zone(fight.zoneName)
		for _, monster in ipairs(zone and zone:getMonsters() or {}) do
			local id = monster:getId()
			if not fight.scaledMonsters[id] then
				fight.scaledMonsters[id] = true
				if not isPlayerSide(monster) then
					BD.scaleMonsterHealth(monster, BD.hpMultiplier(fight.level))
				end
			end
		end
	end
	fight.watchEvent = addEvent(BD.watchFight, BD.WATCH_INTERVAL, monsterId)
end

--- Aplica o nivel ao boss e aos jogadores. Chamado pela alavanca logo depois de criar o boss e teleportar.
---@param monster Monster
---@param players Player[]
---@param level number
---@param zone Zone|nil zona da sala (dano sem atacante e HP dos monstros da sala dependem dela)
---@return table fight
function BD.beginFight(monster, players, level, zone)
	level = BD.clampLevel(level)
	local mods = BD.modifiers(level)
	local fight = {
		level = level,
		mods = mods,
		monsterId = monster:getId(),
		raceId = monster:getType():raceId(),
		playerIds = {},
		zoneName = zone and zone:getName() or nil,
		summonIds = {}, -- [summonId] = true (evento registrado)
		scaledMonsters = { [monster:getId()] = true }, -- [monsterId] = true (HP ja aplicado ou nao se aplica)
	}

	if mods.hp ~= 0 then
		BD.scaleMonsterHealth(monster, BD.hpMultiplier(level))
	end
	if mods.noLoot then
		monster:setDropLoot(false)
	end
	-- Nivel 0 sem progresso na Bosstiary (precisa do canary.exe com Monster:setBosstiaryProgress, Fase 5).
	if mods.noBosstiary and monster.setBosstiaryProgress then
		monster:setBosstiaryProgress(false)
	end

	for _, p in ipairs(players) do
		fight.playerIds[p:getId()] = true
		BD.fights[p:getId()] = fight
		p:registerEvent("BossDifficultyDamage")
		p:registerEvent("BossDifficultyMana")
		p:sendTextMessage(BD.MSG_TYPE, string.format(BD.MSG_FIGHT_START, monster:getName(), level))
	end
	BD.bossFights[monster:getId()] = fight
	BD.monsterLevels[monster:getId()] = level
	BD.watchFight(monster:getId())
	return fight
end

--- Escala o dano recebido pelos jogadores da luta e pelos summons deles (e nao o dano que eles causam).
--- O Canary entrega o dano negativo ao onHealthChange (o abs vem depois) e o mana drain com o sinal do pacote; por isso
--- a conta usa o valor absoluto e devolve com o sinal de entrada.
--- Magic Shield: o onHealthChange roda antes de o dano ser dividido entre vida e mana, entao ja sai escalado aqui.
---@param creature Creature
---@param attacker Creature|nil
---@param damage number
---@param damageType number
---@return number
function BD.scaleDamage(creature, attacker, damage, damageType)
	if damage == 0 or damageType == COMBAT_HEALING then
		return damage
	end
	-- Agony Damage em % da vida nao escala (correcao de 2026-08-18) e ignora Barrier/Magic Shield/Gift of Life.
	if damageType == BD.COMBAT_AGONY then
		return damage
	end
	local fight = BD.fights[creature:getId()]
	if not fight then
		local master = creature:getMaster()
		if master then
			fight = BD.fights[master:getId()]
		end
	end
	if not fight or fight.mods.damageTaken == 0 then
		return damage
	end
	if attacker then
		-- Autodano, dano de outro jogador ou de summon de jogador nao escala: so o que vem dos monstros.
		if attacker:getId() == creature:getId() or isPlayerSide(attacker) then
			return damage
		end
	elseif not BD.inFightZone(fight, creature) then
		-- Sem atacante (campo, magia da sala, condicao cujo dono sumiu): so dentro da sala da luta.
		return damage
	end
	local scaled = math.floor(math.abs(damage) * BD.damageMultiplier(fight.level) + 0.5)
	if damage < 0 then
		return -scaled
	end
	return scaled
end

--- Mana drain recebido (onManaChange). So escala o que vem de um monstro: poções e magias de mana tem o proprio
--- jogador como atacante, e mana sem atacante pode ser ganho. ASSUMED(15.30): "damage taken" inclui mana drain.
---@param creature Creature
---@param attacker Creature|nil
---@param damage number
---@param damageType number
---@return number
function BD.scaleManaDamage(creature, attacker, damage, damageType)
	if not attacker or damageType ~= COMBAT_MANADRAIN then
		return damage
	end
	return BD.scaleDamage(creature, attacker, damage, damageType)
end

--- Titulos ganhos ao vencer no nivel (os de limiar <= nivel; nivel 0 nao da titulo).
---@param bossName string
---@param level number
---@return string[]
function BD.titlesForVictory(bossName, level)
	local info = BD.bossInfo and BD.bossInfo[bossName:lower()]
	local titles = {}
	if not info or not info.titles or level < 1 then
		return titles
	end
	local thresholds = {}
	for threshold in pairs(info.titles) do
		thresholds[#thresholds + 1] = threshold
	end
	table.sort(thresholds)
	for _, threshold in ipairs(thresholds) do
		if level >= threshold then
			titles[#titles + 1] = info.titles[threshold]
		end
	end
	return titles
end

--- Recompensas da vitoria que dependem do C++ da Fase 5: titulos e Phosphorus Record.
---@param player Player
---@param bossName string
---@param level number
function BD.grantVictoryRewards(player, bossName, level)
	if level < 1 then
		return
	end
	if player.addTitle then
		for _, title in ipairs(BD.titlesForVictory(bossName, level)) do
			local id = BD.TITLE_IDS[title]
			if id and not (BD.hasTitle and BD.hasTitle(player, title)) then
				player:addTitle(id)
			end
		end
	end
	if bossName:lower() == BD.RECORD_BOSS and db and db.asyncQuery then
		db.asyncQuery(string.format("UPDATE `players` SET `%s` = GREATEST(`%s`, %d) WHERE `id` = %d", BD.RECORD_COLUMN, BD.RECORD_COLUMN, level, player:getGuid()))
	end
end

--- Chamado quando o boss morre: registra a vitoria de quem participou.
---@param monster Monster
function BD.onBossDeath(monster)
	local fight = BD.bossFights[monster:getId()]
	if not fight then
		return
	end
	BD.bossFights[monster:getId()] = nil
	local monsterId = monster:getId()
	addEvent(function()
		BD.monsterLevels[monsterId] = nil
	end, BD.MONSTER_LEVEL_KEEP)
	for playerId in pairs(fight.playerIds) do
		local player = Player(playerId)
		if player then
			local before = BD.getUnlocked(player, fight.raceId)
			local after = BD.registerVictory(player, fight.raceId, fight.level)
			BD.grantVictoryRewards(player, monster:getName(), fight.level)
			if after > before and BD.MSG_UNLOCKED then
				player:sendTextMessage(BD.MSG_TYPE, string.format(BD.MSG_UNLOCKED, after, monster:getName()))
			end
		end
	end
	BD.endFight(fight)
end

--- Cancela a luta (tempo esgotado, sala limpa): nada e registrado.
---@param monsterId number
function BD.cancel(monsterId)
	local fight = BD.bossFights[monsterId]
	if not fight then
		return
	end
	BD.bossFights[monsterId] = nil
	BD.monsterLevels[monsterId] = nil
	BD.endFight(fight)
end

---@param fight table
function BD.endFight(fight)
	fight.ended = true
	if fight.watchEvent then
		stopEvent(fight.watchEvent)
		fight.watchEvent = nil
	end
	for playerId in pairs(fight.playerIds) do
		if BD.fights[playerId] == fight then
			BD.fights[playerId] = nil
		end
	end
end

--- Nivel da luta de um boss (nil se o boss nao usa o sistema). Usado pelo bau de recompensa.
---@param monsterId number
---@return number|nil
function BD.levelOfMonster(monsterId)
	return BD.monsterLevels[monsterId]
end

--- Limpa o estado de um jogador que saiu (logout) para nao vazar memoria nem aplicar dano fora da luta.
---@param playerId number
function BD.dropPlayer(playerId)
	BD.fights[playerId] = nil
end
