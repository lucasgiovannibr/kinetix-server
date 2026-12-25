-- Tibiadrome: registros do sistema. Regras em data/libs/systems/tibiadrome.lua.
-- So vale no datapack global (o mapa do otservbr tem o drome de Thais completo).

if not IsRunningGlobalDatapack() then
	return
end

local TD = Tibiadrome

local function dromeAt(position, field)
	for key, drome in pairs(TD.DROMES) do
		drome.key = key
		if field == "lever" and drome.lever == position then
			return drome
		elseif field == "hall" and TD.isInHall(drome, position) then
			return drome
		elseif field == "arena" and TD.isInArena(drome, position) then
			return drome
		elseif field == "leaderboard" and drome.leaderboard == position then
			return drome
		end
	end
	return nil
end

----------------------------------------------------------------------------------------------------
-- Boot: alavanca, chamas, placar, NPC e zona da arena
----------------------------------------------------------------------------------------------------

local function prepareDrome(key, drome)
	drome.key = key
	local leverTile = Tile(drome.lever)
	if leverTile then
		local lever = leverTile:getItemById(TD.LEVER_ITEM) or leverTile:getItemById(TD.LEVER_ITEM + 1)
		if not lever then
			lever = Game.createItem(TD.LEVER_ITEM, 1, drome.lever)
		end
		if lever then
			lever:setActionId(TD.LEVER_AID)
		end
	else
		logger.warn("[Tibiadrome] {}: no tile for the lever at {}", drome.name, drome.lever)
	end

	-- Chamas salao -> arena: sem destino; so a luta leva para dentro.
	for _, position in ipairs(drome.entryFlames) do
		local tile = Tile(position)
		local flame = tile and tile:getItemById(1959)
		if flame then
			local teleport = flame.setDestination and flame or Teleport(flame:getUniqueId())
			if teleport and teleport.setDestination then
				teleport:setDestination(Position(0, 0, 0))
			end
			flame:setActionId(TD.ENTRY_FLAME_AID)
		else
			logger.warn("[Tibiadrome] {}: no entry flame at {}", drome.name, position)
		end
	end

	local boardTile = Tile(drome.leaderboard)
	local board = boardTile and boardTile:getItemById(23548)
	if board then
		board:setActionId(TD.LEADERBOARD_AID)
	end

	if drome.npc then
		local npc = Game.createNpc(drome.npc.name, drome.npc.position, false, true)
		if npc then
			npc:setMasterPos(drome.npc.position)
		else
			logger.warn("[Tibiadrome] {}: could not create NPC {}", drome.name, drome.npc.name)
		end
	end
end

local startup = GlobalEvent("TibiadromeStartup")

function startup.onStartup()
	for key, drome in pairs(TD.DROMES) do
		prepareDrome(key, drome)
	end
	TD.checkRota()
	logger.info("[Tibiadrome] rotation #{}; modifiers: {}", TD.currentRota(), table.concat(TD.activeModifiers(), ", "))
	return true
end

startup:register()

local rotaCheck = GlobalEvent("TibiadromeRotation")

function rotaCheck.onThink(interval)
	TD.checkRota()
	return true
end

rotaCheck:interval(60 * 1000)
rotaCheck:register()

-- Sair da arena por escada, chama ou qualquer outro caminho encerra a participacao.
for key, drome in pairs(TD.DROMES) do
	local zone = Zone("tibiadrome." .. key .. ".arena")
	zone:addArea(drome.arena.from, drome.arena.to)
	local zoneEvent = ZoneEvent(zone)
	function zoneEvent.afterLeave(_, creature)
		local player = creature and creature:getPlayer()
		if not player or not TD.isFighting(player) then
			return
		end
		local playerId = player:getId()
		addEvent(function()
			local current = Player(playerId)
			if current and TD.isFighting(current) and not TD.isInArena(drome, current:getPosition()) then
				TD.removePlayer(current, "left")
			end
		end, 0)
	end
	zoneEvent:register()
end

----------------------------------------------------------------------------------------------------
-- Alavanca, placar, chamas e sementes
----------------------------------------------------------------------------------------------------

local lever = Action()

function lever.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	local drome = dromeAt(item:getPosition(), "lever")
	if not drome then
		return false
	end
	if TD.startFight(player, drome.key) then
		item:transform(item:getId() == TD.LEVER_ITEM and TD.LEVER_ITEM + 1 or TD.LEVER_ITEM)
	end
	return true
end

lever:aid(TD.LEVER_AID)
lever:register()

local leaderboard = Action()

function leaderboard.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	local rota = TD.currentRota()
	local lines = { string.format("Tibiadrome - rotation #%d", rota) }
	local left = math.max(0, TD.rotaEnd(rota) - os.time())
	lines[#lines + 1] = string.format("Next rotation in %d days, %d hours.", math.floor(left / 86400), math.floor(left % 86400 / 3600))
	local names = {}
	for _, key in ipairs(TD.activeModifiers(rota)) do
		local modifier = TD.MODIFIER_BY_KEY[key]
		names[#names + 1] = modifier.name .. ": " .. modifier.description
	end
	lines[#lines + 1] = "\nModifiers:\n" .. table.concat(names, "\n")
	lines[#lines + 1] = "\nLeaderboard:"
	local top = TD.topOfRota(rota, 20)
	if #top == 0 then
		lines[#lines + 1] = "Nobody has beaten a wave yet."
	end
	for rank, entry in ipairs(top) do
		lines[#lines + 1] = string.format("%d. %s - drome level %d", rank, entry.name, entry.level)
	end
	lines[#lines + 1] = string.format("\nYour drome level: %d. Your starting level: %d.", TD.getDromeLevel(player), TD.getStartLevel(player))
	player:popupFYI(table.concat(lines, "\n"))
	return true
end

leaderboard:aid(TD.LEADERBOARD_AID)
leaderboard:register()

local entryFlame = MoveEvent()

function entryFlame.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return true
	end
	local drome = dromeAt(Position(position.x, position.y + 3, position.z), "hall")
	local back = drome and drome.entryFlamesBack or fromPosition
	player:teleportTo(back)
	back:sendMagicEffect(CONST_ME_TELEPORT)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Use the lever to start a Tibiadrome fight. The leader of a party takes the whole party (up to 5 players) that is in this room.")
	return true
end

entryFlame:type("stepin")
entryFlame:aid(TD.ENTRY_FLAME_AID)
entryFlame:register()

local seed = MoveEvent()

function seed.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if player then
		TD.onSeedStep(player, position)
	end
	return true
end

seed:type("stepin")
seed:aid(TD.SEED_AID)
seed:register()

----------------------------------------------------------------------------------------------------
-- Eventos dos lutadores e dos monstros
----------------------------------------------------------------------------------------------------

local damage = CreatureEvent("TibiadromeDamage")

function damage.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	if primaryDamage > 0 and primaryType ~= COMBAT_HEALING then
		TD.onMonsterMelee(creature, attacker, origin)
	end
	primaryDamage = TD.scaleDamage(creature, attacker, primaryDamage, primaryType)
	secondaryDamage = TD.scaleDamage(creature, attacker, secondaryDamage, secondaryType)
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

damage:register()

local mana = CreatureEvent("TibiadromeMana")

function mana.onManaChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	primaryDamage = TD.scaleDamage(creature, attacker, primaryDamage, primaryType)
	secondaryDamage = TD.scaleDamage(creature, attacker, secondaryDamage, secondaryType)
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

mana:register()

-- Sem morte no drome: quem cairia sai da luta com a vida e a mana da entrada.
local prepareDeath = CreatureEvent("TibiadromePrepareDeath")

function prepareDeath.onPrepareDeath(creature, killer, realDamage)
	local player = creature:getPlayer()
	if not player or not TD.isFighting(player) then
		return true
	end
	player:addHealth(1)
	local playerId = player:getId()
	addEvent(function()
		local current = Player(playerId)
		if current then
			TD.removePlayer(current, "died")
		end
	end, 0)
	return false
end

prepareDeath:register()

local logout = CreatureEvent("TibiadromeLogout")

function logout.onLogout(player)
	if TD.isFighting(player) then
		TD.removePlayer(player, "logout")
	end
	return true
end

logout:register()

local monsterDeath = CreatureEvent("TibiadromeMonsterDeath")

function monsterDeath.onDeath(creature, corpse, killer, mostDamageKiller, lastHitUnjustified, mostDamageUnjustified)
	local monster = creature:getMonster()
	if monster then
		TD.onMonsterDeath(monster, killer)
	end
	if corpse and corpse:isItem() then
		corpse:remove()
	end
	return true
end

monsterDeath:register()

-- Login: aplica rotacoes passadas, entrega premios e limpa luta interrompida (servidor reiniciado).
local login = CreatureEvent("TibiadromeLogin")

function login.onLogin(player)
	TD.syncPlayer(player)
	local store = player:kv():scoped(TD.STORAGE_SCOPE)
	if store:get("fighting") and not TD.isFighting(player) then
		store:remove("fighting")
		local drome = dromeAt(player:getPosition(), "arena")
		if drome then
			player:teleportTo(drome.hallCenter)
		end
	end
	TD.claimRewards(player)
	return true
end

login:register()

----------------------------------------------------------------------------------------------------
-- Comando de GM para testar: /drome info | close | reset | start <n> | points <n> | mods <a,b>
----------------------------------------------------------------------------------------------------

local command = TalkAction("/drome")

function command.onSay(player, words, param)
	logCommand(player, words, param)
	local action, value = param:match("^%s*(%S+)%s*(.-)%s*$")
	action = action and action:lower() or "info"
	local rota = TD.currentRota()
	if action == "close" then
		local closed = TD.forceCloseRota()
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("Tibiadrome rotation #%d closed. Current rotation: #%d.", closed, TD.currentRota()))
	elseif action == "reset" then
		player:kv():scoped(TD.STORAGE_SCOPE):remove("cooldown")
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Tibiadrome cooldown removed.")
	elseif action == "start" then
		TD.setStartLevel(player, tonumber(value) or 0)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("Starting level set to %d.", TD.getStartLevel(player)))
	elseif action == "points" then
		TD.addPoints(player, tonumber(value) or 0)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("You have %d drome points.", TD.getPoints(player)))
	elseif action == "mods" then
		local keys = {}
		for key in value:gmatch("[^,%s]+") do
			if TD.MODIFIER_BY_KEY[key] then
				keys[#keys + 1] = key
			end
		end
		kv.scoped(TD.STORAGE_SCOPE):set("modifiers-" .. rota, table.concat(keys, ","))
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Modifiers of this rotation: " .. table.concat(TD.activeModifiers(rota), ", ") .. ". Keys: somersault, goingdown, corpses, escalated, lava, beam, tanked, sorrow, roots.")
	else
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("Rotation #%d, modifiers %s. Drome level %d, starting level %d, points %d, cooldown %d s.", rota, table.concat(TD.activeModifiers(rota), ", "), TD.getDromeLevel(player), TD.getStartLevel(player), TD.getPoints(player), TD.cooldownLeft(player)))
	end
	return true
end

command:separator(" ")
command:groupType("god")
command:register()
