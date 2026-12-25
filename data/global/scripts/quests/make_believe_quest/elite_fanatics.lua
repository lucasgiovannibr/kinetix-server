-- Room of the Elite Fanatics (Make Believe Quest), between Maior Domus and Phosphorus.
-- From the wikis: the lever brings six Elite Fanatics, which heal each other a lot. At about 40% of the health they turn into Petrified
-- Fanatics, which the players push. With one on each ornamented floor, an orange teleport in the north leads to the lever of Phosphorus.
-- ASSUMED(15.30): every number in "config" with this mark, because no source gives it, and that a petrified one never dies.
EliteFanatics = EliteFanatics or {}
local Room = EliteFanatics

local CENTER = Position(34328, 32452, 4)

local config = {
	tick = 500,
	amount = 6,
	lever = MakeBelieve.at(CENTER, 0, 7),
	floors = {},
	stoneAt = 0.4,
	heal = { every = 2, radius = 4, amount = { 500, 900 } }, -- seconds, tiles and health for each neighbour, ASSUMED(15.30)
	teleport = { item = 37000, position = MakeBelieve.at(CENTER, 0, -6), to = Position(34330, 32423, 4) },
	open = 60, -- seconds the teleport stays, ASSUMED(15.30)
}
for _, y in ipairs({ -2, 2 }) do
	for _, x in ipairs({ -6, 0, 6 }) do
		table.insert(config.floors, MakeBelieve.at(CENTER, x, y))
	end
end
Room.config = config

local zone = Zone("make-believe.fanatics")
zone:addArea(MakeBelieve.at(CENTER, -11, -8), MakeBelieve.at(CENTER, 11, 8))

function Room.hasPassed(player)
	return player:kv():scoped("make-believe"):get("fanatics") == true
end

local function closeTeleport()
	local tile = Tile(config.teleport.position)
	local item = tile and tile:getItemById(config.teleport.item)
	if item then
		item:remove()
	end
end

function Room.stop()
	local state = Room.state
	if not state then
		return
	end
	Room.state = nil
	if state.event then
		stopEvent(state.event)
	end
	for id in pairs(state.minions) do
		MakeBelieve.removeMonster(id)
	end
	closeTeleport()
end

local function petrify(state, fanatic)
	local position, share = fanatic:getPosition(), fanatic:getHealth() / fanatic:getMaxHealth()
	state.elites[fanatic:getId()] = nil
	state.minions[fanatic:getId()] = nil
	fanatic:remove()
	local stone = Game.createMonster("Petrified Fanatic", position, false, true)
	if not stone then
		-- no room for the stone: a new fanatic takes its place in the next tick
		return
	end
	-- it does not walk by itself, but the players can push it
	stone:changeSpeed(-stone:getSpeed())
	stone:setHealth(math.max(1, math.floor(stone:getMaxHealth() * share)))
	stone:registerEvent("EliteFanaticsHealth")
	state.minions[stone:getId()] = true
	state.stones[stone:getId()] = true
	position:sendMagicEffect(CONST_ME_STONES)
end

local health = CreatureEvent("EliteFanaticsHealth")
function health.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	local state = Room.state
	if not state or primaryType == COMBAT_HEALING then
		return primaryDamage, primaryType, secondaryDamage, secondaryType
	end
	local id = creature:getId()
	local least = state.elites[id] and math.floor(creature:getMaxHealth() * config.stoneAt) or 1
	local current, first, second = creature:getHealth(), math.abs(primaryDamage), math.abs(secondaryDamage)
	if current - first - second > least then
		return primaryDamage, primaryType, secondaryDamage, secondaryType
	end
	if state.elites[id] and not state.turning[id] then
		state.turning[id] = true
		addEvent(function()
			local fanatic = Monster(id)
			if Room.state == state and fanatic then
				petrify(state, fanatic)
			end
		end, 50)
	end
	return -math.max(0, current - least), primaryType, 0, secondaryType
end
health:register()

local function spawnFanatic(state)
	local position = MakeBelieve.randomPosition(CENTER, 8, 4)
	local fanatic = position and MakeBelieve.spawn(state, "Elite Fanatic", position)
	if fanatic then
		fanatic:registerEvent("EliteFanaticsHealth")
		state.elites[fanatic:getId()] = true
	end
end

local function healOthers(state)
	for id in pairs(state.elites) do
		local fanatic = Monster(id)
		local center = fanatic and fanatic:getPosition()
		for otherId in pairs(state.elites) do
			local other = center and otherId ~= id and not state.turning[otherId] and Monster(otherId)
			if other and other:getHealth() < other:getMaxHealth() and MakeBelieve.distance(center, other:getPosition()) <= config.heal.radius then
				other:addHealth(math.random(config.heal.amount[1], config.heal.amount[2]))
				other:getPosition():sendMagicEffect(CONST_ME_MAGIC_BLUE)
			end
		end
	end
end

local function allOnFloors(state)
	local taken = {}
	for id in pairs(state.stones) do
		local stone = Monster(id)
		for index, floor in ipairs(config.floors) do
			if stone and stone:getPosition() == floor then
				taken[index] = true
			end
		end
	end
	return MakeBelieve.count(taken) == #config.floors
end

function Room.think()
	local state = Room.state
	if not state then
		return
	end
	local time = systemTime()
	if (#zone:getPlayers() == 0 and not Room.keepWithoutPlayers) or (state.closes and time >= state.closes) then
		Room.stop()
		return
	end
	state.event = addEvent(Room.think, config.tick)
	if state.closes then
		return
	end
	for _, list in ipairs({ state.elites, state.stones }) do
		for id in pairs(list) do
			if not Monster(id) then
				list[id] = nil
			end
		end
	end
	for _ = 1, config.amount - MakeBelieve.count(state.elites) - MakeBelieve.count(state.stones) do
		spawnFanatic(state)
	end
	if time >= state.nextHeal then
		state.nextHeal = time + config.heal.every * 1000
		healOthers(state)
	end
	if allOnFloors(state) then
		state.closes = time + config.open * 1000
		Game.createItem(config.teleport.item, 1, config.teleport.position)
		config.teleport.position:sendMagicEffect(CONST_ME_TELEPORT)
	end
end

---@return boolean the fanatics came
function Room.start()
	if Room.state then
		return false
	end
	Room.state = {
		minions = {}, -- [id] = true, everything to remove at the end
		elites = {}, -- [id] = true
		stones = {}, -- [id] = true
		turning = {}, -- [id] = true, about to become a stone
		nextHeal = systemTime() + config.heal.every * 1000,
	}
	Room.think()
	return Room.state ~= nil
end

local lever = Action()
function lever.onUse(player, item, fromPosition)
	if not Room.start() then
		player:sendTextMessage(MESSAGE_FAILURE, "The Elite Fanatics are already here.") -- ASSUMED(15.30): the text
	end
	return true
end
lever:position(config.lever)
lever:register()

local step = MoveEvent()
function step.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if player and Room.state and Room.state.closes then
		player:kv():scoped("make-believe"):set("fanatics", true)
		player:teleportTo(config.teleport.to)
		config.teleport.to:sendMagicEffect(CONST_ME_TELEPORT)
	end
	return true
end
step:type("stepin")
step:position(config.teleport.position)
step:register()
