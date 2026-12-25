-- The Percht Queen: she starts frozen and only four warm fires, lured to her, thaw her.
-- Cold is the enemy: who stays away from a lit bonfire, or goes north without burning, is thrown out.
local config = {
	queen = Position(33758, 31050, 9),
	exit = Position(33790, 31104, 9),
	exitPortal = Position(33744, 31065, 8),
	zone = { from = Position(33742, 31048, 8), to = Position(33772, 31076, 9) },
	coldLine = 31058, -- the snow of the queen is from this row to the north
	warmBonfire = Position(33743, 31061, 8),
	torchPosition = Position(33744, 31061, 8),
	vortex = Position(33745, 31059, 8),
	bonfire = Position(33758, 31074, 9),
	warmFirePosition = Position(33758, 31073, 9),
	rushWood = Position(33769, 31062, 9),
	branchPosition = Position(33768, 31062, 9),
	warmTime = 60, -- in seconds
	burningTime = 60,
	blazingTime = 120, -- ASSUMED(15.40)
	branchesPerFire = 20,
	branchesPerTree = 5,
	treeRespawn = 5, -- ASSUMED(15.40)
	warmFiresToThaw = 4,
	warmFireRange = 3, -- ASSUMED(15.40)
	minionInterval = 20, -- ASSUMED(15.40): time and number of the minions
	minionsPerPlayer = 2,
	maxMinions = 6,
	maxTorches = 5,
}

local ITEM_WARM_BONFIRE, ITEM_WARM_BONFIRE_SOUTH = 30250, 30251
local ITEM_BURN_OUT, ITEM_SMOLDERING, ITEM_BLAZING = 30252, 30253, 30254
local ITEM_TORCH, ITEM_BRANCH, ITEM_RUSH_WOOD = 30214, 30226, 30224
local ITEM_QUEEN = 30340
local LOOK_FROZEN, LOOK_THAWED = 30340, 30341
local LOOK_LEAF_GOLEM, LOOK_BURNING = 567, 49 -- ASSUMED(15.40): the look of who burns
local QUEEN_NAME, WARM_FIRE, MINION = "The Percht Queen", "Warm Fire", "Percht Minion"

local fight = nil
local zone = Zone("boss." .. toKey(QUEEN_NAME))

local function setLook(player, lookType, seconds)
	player:removeCondition(CONDITION_OUTFIT)
	if lookType then
		local condition = Condition(CONDITION_OUTFIT)
		condition:setOutfit({ lookType = lookType })
		condition:setTicks(seconds and seconds * 1000 or -1)
		player:addCondition(condition)
	end
end

local function findBonfire()
	local tile = Tile(config.bonfire)
	if not tile then
		return nil
	end
	for _, itemId in ipairs({ ITEM_BURN_OUT, ITEM_SMOLDERING, ITEM_BLAZING, ITEM_WARM_BONFIRE_SOUTH }) do
		local item = tile:getItemById(itemId)
		if item then
			return item
		end
	end
	return nil
end

local function setBonfire(itemId)
	local bonfire = findBonfire()
	if bonfire and bonfire:getId() ~= itemId then
		bonfire:transform(itemId)
	end
end

local function removeFrom(position, itemId)
	local tile = Tile(position)
	local item = tile and tile:getItemById(itemId)
	while item do
		item:remove()
		item = tile:getItemById(itemId)
	end
end

local function resetRoom()
	setBonfire(ITEM_BURN_OUT)
	removeFrom(config.rushWood, ITEM_RUSH_WOOD)
	for _, position in ipairs(zone:getPositions()) do
		removeFrom(position, ITEM_BRANCH)
		removeFrom(position, ITEM_TORCH)
	end
end

local function getState(player)
	local state = fight.players[player:getGuid()]
	if not state then
		state = { warmUntil = os.time() + config.warmTime, burningUntil = 0, leaf = false, warned = false }
		fight.players[player:getGuid()] = state
	end
	return state
end

local function freeze(player, text)
	local position = player:getPosition()
	position:sendMagicEffect(CONST_ME_GIANTICE)
	player:teleportTo(config.exit)
	config.exit:sendMagicEffect(CONST_ME_TELEPORT)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, text)
end

local function isNearFire(position)
	if position.z == config.warmBonfire.z then
		return position:getDistance(config.warmBonfire) <= 2
	end
	if position:getDistance(config.bonfire) > 2 then
		return false
	end
	local bonfire = findBonfire()
	return bonfire ~= nil and bonfire:getId() ~= ITEM_BURN_OUT
end

local function setFrozen(queen, frozen)
	fight.frozen = frozen
	fight.warmFires = 0
	queen:immune(frozen)
	queen:setOutfit({ lookTypeEx = frozen and LOOK_FROZEN or LOOK_THAWED })
	queen:getPosition():sendMagicEffect(frozen and CONST_ME_GIANTICE or CONST_ME_FIREAREA)
end

local function updatePlayer(player, now)
	local state = getState(player)
	if state.burningUntil > 0 and now >= state.burningUntil then
		state.burningUntil = 0
		setLook(player, state.leaf and LOOK_LEAF_GOLEM or nil)
	end

	-- After her death the cold is gone and the loot can be taken
	if fight.dead then
		return
	end

	local position = player:getPosition()
	local burning = state.burningUntil > 0
	if burning or isNearFire(position) then
		state.warmUntil = now + config.warmTime
		state.warned = false
	end
	if position.z == config.queen.z and position.y <= config.coldLine and not burning then
		freeze(player, "The cold of the Percht Queen has frozen you. Only who burns can get close to her.")
	elseif now >= state.warmUntil then
		freeze(player, "You were too long away from the warm bonfire and froze.")
	elseif not state.warned and state.warmUntil - now <= 20 then
		state.warned = true
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You are cold.")
	end
end

local function updateWarmFires(queen)
	for _, warmFire in ipairs(zone:getMonstersByName(WARM_FIRE)) do
		local position = warmFire:getPosition()
		if position.z == config.queen.z and position:getDistance(config.queen) <= config.warmFireRange then
			position:sendMagicEffect(CONST_ME_FIREAREA)
			warmFire:remove()
			if fight.frozen then
				fight.warmFires = fight.warmFires + 1
				queen:getPosition():sendMagicEffect(CONST_ME_HITBYFIRE)
				if fight.warmFires >= config.warmFiresToThaw then
					setFrozen(queen, false)
				end
			end
		end
	end
end

local function updateRushWood(players, now)
	if fight.treeUses > 0 or now < fight.treeAt then
		return
	end
	for _, player in ipairs(players) do
		local position = player:getPosition()
		if getState(player).leaf and position.z == config.rushWood.z and position:getDistance(config.rushWood) <= 3 then
			if Game.createItem(ITEM_RUSH_WOOD, 1, config.rushWood) then
				fight.treeUses = config.branchesPerTree
				config.rushWood:sendMagicEffect(CONST_ME_GREEN_RINGS)
			end
			return
		end
	end
end

local function updateMinions(players, now)
	if now < fight.minionsAt then
		return
	end
	fight.minionsAt = now + config.minionInterval
	local limit = math.min(#players * config.minionsPerPlayer, config.maxMinions)
	for _ = zone:countMonsters(MINION) + 1, limit do
		local position = players[math.random(#players)]:getPosition()
		if position.z == config.queen.z then
			local minion = Game.createMonster(MINION, position, true, false)
			if minion then
				minion:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
			end
		end
	end
end

local function tick(id)
	if not fight or fight.id ~= id then
		return
	end

	local now = os.time()
	for _, player in ipairs(zone:getPlayers()) do
		updatePlayer(player, now)
	end

	local players = zone:getPlayers()
	if #players == 0 then
		fight = nil
		zone:removeMonsters()
		resetRoom()
		return
	end

	local queen = Creature(fight.queenId)
	if queen and not fight.dead then
		updateWarmFires(queen)
		updateRushWood(players, now)
		updateMinions(players, now)
	end
	if fight.blazingUntil > 0 and now >= fight.blazingUntil then
		fight.blazingUntil = 0
		setBonfire(ITEM_BURN_OUT)
	end
	addEvent(tick, 1000, id)
end

local lever = BossLever({
	boss = {
		name = QUEEN_NAME,
		createFunction = function()
			local queen = Game.createMonster(QUEEN_NAME, config.queen, false, true)
			if not queen then
				return false
			end
			queen:registerEvent("BossLeverOnDeath")
			queen:registerEvent("PerchtQueenIce")
			queen:registerEvent("PerchtQueenDeath")
			resetRoom()

			local now = os.time()
			fight = {
				id = now,
				queenId = queen:getId(),
				players = {},
				branches = 0,
				blazingUntil = 0,
				treeUses = 0,
				treeAt = now,
				minionsAt = now + config.minionInterval,
			}
			setFrozen(queen, true)
			addEvent(tick, 1000, fight.id)
			return true
		end,
	},
	timeToFightAgain = 20 * 60 * 60,
	timeToDefeat = 25 * 60,
	playerPositions = {
		{ pos = Position(33790, 31098, 9), teleport = Position(33744, 31062, 8) },
		{ pos = Position(33790, 31099, 9), teleport = Position(33743, 31062, 8) },
		{ pos = Position(33790, 31100, 9), teleport = Position(33744, 31063, 8) },
		{ pos = Position(33790, 31101, 9), teleport = Position(33743, 31063, 8) },
		{ pos = Position(33790, 31102, 9), teleport = Position(33744, 31060, 8) },
	},
	specPos = config.zone,
	exit = config.exit,
})
lever:position(Position(33790, 31097, 9))
lever:register()

-- Nobody leaves the room as a leaf golem or burning
local zoneEvent = ZoneEvent(zone)

function zoneEvent.afterLeave(_, creature)
	local player = creature:getPlayer()
	if not player or not fight then
		return
	end
	local state = fight.players[player:getGuid()]
	if state and (state.leaf or state.burningUntil > 0) then
		setLook(player)
	end
	fight.players[player:getGuid()] = nil
end

zoneEvent:register()

local ice = CreatureEvent("PerchtQueenIce")

function ice.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	if fight and not fight.frozen and creature:getId() == fight.queenId and (primaryType == COMBAT_ICEDAMAGE or secondaryType == COMBAT_ICEDAMAGE) then
		-- ASSUMED(15.40): she needs all the warm fires again
		setFrozen(creature, true)
		return 0, primaryType, 0, secondaryType
	end
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

ice:register()

-- The event goes from December to January, so both months count as the same year
local function currentEdition()
	return tonumber(os.date("%Y", os.time() - 60 * 24 * 60 * 60))
end

-- One part of the outfit for each year in which the player defeats her
local function giveOutfit(player)
	local kv = player:kv():scoped("percht-queens-island")
	if kv:get("last-edition") == currentEdition() then
		return
	end

	local parts = (kv:get("editions") or 0) + 1
	kv:set("last-edition", currentEdition())
	kv:set("editions", parts)
	for _, lookType in ipairs({ 1161, 1162 }) do
		if parts == 1 then
			player:addOutfit(lookType)
		elseif parts <= 3 then
			player:addOutfitAddon(lookType, parts - 1)
		end
	end
	if parts == 1 then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You received the Percht Raider outfit.")
	elseif parts <= 3 then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You received an addon of the Percht Raider outfit.")
	end
end

local death = CreatureEvent("PerchtQueenDeath")

function death.onDeath(creature)
	if fight and fight.queenId == creature:getId() then
		fight.dead = true
		for _, name in ipairs({ MINION, WARM_FIRE }) do
			for _, monster in ipairs(zone:getMonstersByName(name)) do
				monster:remove()
			end
		end
	end
	onDeathForDamagingPlayers(creature, function(_, player)
		giveOutfit(player)
	end)
	return true
end

death:register()

local warmBonfire = Action()

function warmBonfire.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	local tile = Tile(config.torchPosition)
	if not fight or not tile or tile:getItemCountById(ITEM_TORCH) >= config.maxTorches then
		return true
	end
	local torch = Game.createItem(ITEM_TORCH, 1, config.torchPosition)
	if torch then
		torch:decay()
		config.torchPosition:sendMagicEffect(CONST_ME_HITBYFIRE)
	end
	return true
end

warmBonfire:position(config.warmBonfire)
warmBonfire:register()

local torch = Action()

function torch.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not fight or not target or not target.isItem or not target:isItem() or target:getId() ~= ITEM_BURN_OUT or toPosition ~= config.bonfire then
		return false
	end
	item:remove()
	fight.branches = 0
	setBonfire(ITEM_SMOLDERING)
	config.bonfire:sendMagicEffect(CONST_ME_HITBYFIRE)
	return true
end

torch:id(ITEM_TORCH)
torch:register()

local branch = Action()

function branch.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not fight or not target or not target.isItem or not target:isItem() or target:getId() ~= ITEM_SMOLDERING or toPosition ~= config.bonfire then
		return false
	end
	item:remove()
	fight.branches = fight.branches + 1
	config.bonfire:sendMagicEffect(CONST_ME_HITBYFIRE)
	player:sendTextMessage(MESSAGE_FAILURE, ("Branches in the bonfire: %d of %d."):format(fight.branches, config.branchesPerFire))
	if fight.branches >= config.branchesPerFire then
		setBonfire(ITEM_BLAZING)
		fight.blazingUntil = os.time() + config.blazingTime
		Game.createMonster(WARM_FIRE, config.warmFirePosition, true, true)
	end
	return true
end

branch:id(ITEM_BRANCH)
branch:register()

local blazingBonfire = Action()

function blazingBonfire.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not fight or fromPosition ~= config.bonfire then
		return false
	end
	getState(player).burningUntil = os.time() + config.burningTime
	setLook(player, LOOK_BURNING)
	player:getPosition():sendMagicEffect(CONST_ME_HITBYFIRE)
	return true
end

blazingBonfire:id(ITEM_BLAZING)
blazingBonfire:register()

local rushWood = Action()

function rushWood.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not fight or fight.treeUses < 1 then
		return false
	end
	Game.createItem(ITEM_BRANCH, 1, config.branchPosition)
	config.branchPosition:sendMagicEffect(CONST_ME_GREEN_RINGS)
	fight.treeUses = fight.treeUses - 1
	if fight.treeUses == 0 then
		fight.treeAt = os.time() + config.treeRespawn
		item:remove()
	end
	return true
end

rushWood:id(ITEM_RUSH_WOOD)
rushWood:register()

local vortex = MoveEvent()

function vortex.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player or not fight then
		return true
	end
	local state = getState(player)
	state.leaf = true
	if state.burningUntil == 0 then
		setLook(player, LOOK_LEAF_GOLEM)
	end
	position:sendMagicEffect(CONST_ME_SMALLPLANTS)
	return true
end

vortex:position(config.vortex)
vortex:register()

SimpleTeleport(config.exitPortal, config.exit)

-- She is also an item of the map; the fight puts the creature there
local startup = GlobalEvent("PerchtQueenRoom")

function startup.onStartup()
	removeFrom(config.queen, ITEM_QUEEN)
	resetRoom()
	local tile = Tile(config.exitPortal)
	local portal = tile and tile:getItemById(1949)
	if portal then
		portal:setDestination(Position(0, 0, 0))
	end
	return true
end

startup:register()
