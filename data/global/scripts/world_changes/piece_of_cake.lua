-- A Piece of Cake: golem raids, extraction machines, bridge and giant cake. The rules, the numbers and the mission are in
-- lib/others/piece_of_cake.lua. PieceOfCakeActive comes from the script of the event (data/json/eventscheduler/scripts).
-- ASSUMED(15.40): the texts of the messages, except the one about the eaten layer, and that the isle stays while the reward lasts.
local config = PieceOfCake.config

local GIANT_CAKE = 12085 -- the only piece that can be eaten; the other ones are the edges
local UPPER_CAKE = { [12147] = true, [12148] = true, [12152] = true, [12153] = true, [12154] = true, [12155] = true }
local BRIDGE = 12112
local SHORE = { [4633] = true, [4635] = true }
local bridge = { from = Position(33302, 32053, 7), to = Position(33304, 32058, 7) }
local cake = { from = Position(33283, 32067, 7), to = Position(33334, 32108, 7) }
local safety = Position(33302, 32060, 7)

-- the machine of Liberty Bay is not in the map: a copy of the one of Edron, moved by this
local EDRON = { from = Position(33247, 31801, 7), to = Position(33252, 31804, 7) }
local TO_LIBERTY_BAY = { x = -874, y = 998 }

local function broadcast(message)
	Game.broadcastMessage(message, MESSAGE_EVENT_ADVANCE)
end

local function inside(position, from, to)
	return position.z == from.z and position.x >= from.x and position.x <= to.x and position.y >= from.y and position.y <= to.y
end

local function eachTile(from, to, z, callback)
	for x = from.x, to.x do
		for y = from.y, to.y do
			local tile = Tile(x, y, z)
			if tile then
				callback(tile, Position(x, y, z))
			end
		end
	end
end

local function placeNpc(name, position)
	local npc = Game.createNpc(name, position)
	if npc then
		npc:setMasterPos(npc:getPosition())
	else
		logger.warn("[PieceOfCake] could not create {} at {}", name, position)
	end
end

local function placeBook(position, text)
	local book = Game.createItem(2821, 1, position)
	if book then
		book:setAttribute(ITEM_ATTRIBUTE_TEXT, text)
	end
end

-- ---------------------------------------------------------------- first stage

local function buildLibertyBayMachine()
	eachTile(EDRON.from, EDRON.to, EDRON.from.z, function(tile, position)
		local target = Position(position.x + TO_LIBERTY_BAY.x, position.y + TO_LIBERTY_BAY.y, position.z)
		local targetTile = Tile(target)
		if targetTile and targetTile:getGround() then
			for _, item in ipairs(targetTile:getItems() or {}) do
				item:remove()
			end
			targetTile:getGround():transform(tile:getGround():getId())
			for _, item in ipairs(tile:getItems() or {}) do
				Game.createItem(item:getId(), 1, target)
			end
		end
	end)
end

local function christmasCity(name)
	for _, city in ipairs(Christmas.config.cities) do
		if city.name == name then
			return city
		end
	end
end

-- Fills the streets of the five cities with golems again
---@return number new golems
function PieceOfCake.raid()
	local created = 0
	for _, city in ipairs(config.cities) do
		city.golems = city.golems or {}
		local streets, alive = Christmas.streets(christmasCity(city.name)), {}
		for _, id in ipairs(city.golems) do
			if Monster(id) then
				alive[#alive + 1] = id
			end
		end
		for _ = #alive + 1, config.golemsPerCity do
			local golem = Game.createMonster(config.monster, streets[math.random(#streets)])
			if golem then
				alive[#alive + 1] = golem:getId()
				created = created + 1
			end
		end
		city.golems = alive
	end
	broadcast("Cake golems are raiding Thais, Carlin, Edron, Darashia and Liberty Bay!")
	return created
end

local function removeGolems()
	for _, city in ipairs(config.cities) do
		for _, id in ipairs(city.golems or {}) do
			local golem = Monster(id)
			if golem then
				golem:getPosition():sendMagicEffect(CONST_ME_POFF)
				golem:remove()
			end
		end
		city.golems = {}
	end
end

-- ---------------------------------------------------------------- second stage

-- positions of the pieces of the layer; the map is read once
local function pieces()
	if not PieceOfCake.pieces then
		local list = {}
		eachTile(cake.from, cake.to, cake.from.z, function(tile, position)
			if tile:getItemById(GIANT_CAKE) then
				list[#list + 1] = position
			end
		end)
		PieceOfCake.pieces = list
	end
	return PieceOfCake.pieces
end

function PieceOfCake.countPieces()
	local count = 0
	for _, position in ipairs(pieces()) do
		if Tile(position):getItemById(GIANT_CAKE) then
			count = count + 1
		end
	end
	return count
end

local function regrow()
	for _, position in ipairs(pieces()) do
		if not Tile(position):getItemById(GIANT_CAKE) then
			Game.createItem(GIANT_CAKE, 1, position)
		end
	end
end

local function clearLayer()
	for _, position in ipairs(pieces()) do
		local item = Tile(position):getItemById(GIANT_CAKE)
		if item then
			item:remove()
		end
	end
end

-- The tower gets shorter: each eaten layer takes away the highest of the three floors above the ground
local function clearUpperFloors(eaten)
	for z = 4, math.min(6, 3 + eaten) do
		eachTile(cake.from, cake.to, z, function(tile)
			for _, item in ipairs(tile:getItems() or {}) do
				if UPPER_CAKE[item:getId()] then
					item:remove()
				end
			end
		end)
	end
end

local function toSafety()
	for _, player in ipairs(Game.getPlayers()) do
		if inside(player:getPosition(), cake.from, cake.to) then
			player:teleportTo(safety)
			safety:sendMagicEffect(CONST_ME_TELEPORT)
		end
	end
end

function PieceOfCake.buildBridge()
	eachTile(bridge.from, bridge.to, bridge.from.z, function(tile)
		local ground = tile:getGround()
		if ground and ground:getId() ~= BRIDGE then
			ground:transform(BRIDGE)
		end
	end)
	-- the borders of the water at both ends of the bridge would block the way
	for _, y in ipairs({ bridge.from.y - 1, bridge.to.y + 1 }) do
		eachTile(Position(bridge.from.x, y, bridge.from.z), Position(bridge.to.x, y, bridge.to.z), bridge.from.z, function(tile)
			for _, item in ipairs(tile:getItems() or {}) do
				if SHORE[item:getId()] then
					item:remove()
				end
			end
		end)
	end
end

function PieceOfCake.openIsle()
	PieceOfCake.buildBridge()
	pieces()
	clearUpperFloors(PieceOfCake.getEatenLayers())
	if PieceOfCake.isFinished() then
		clearLayer()
	end
	placeBook(Position(33303, 32060, 7), "The cake has several layers. Many hungry players have to eat a complete layer within half an hour, or it grows back. Some edges cannot be eaten and do not count. When the time is over everybody is moved to safety, and when a layer was eaten the upper ones come down. You do not get hungry while you are logged out.")
end

-- The end of the half hour
---@return boolean the layer was eaten
function PieceOfCake.endRound()
	if PieceOfCake.isFinished() then
		return false
	end
	local eaten = PieceOfCake.countPieces() <= math.floor(#pieces() * (1 - config.layerShare) + 0.0001)
	toSafety()
	if not eaten then
		regrow()
		broadcast("The layer of the cake-tower was not eaten in time. It has grown back!")
		return false
	end
	local layers = PieceOfCake.getEatenLayers() + 1
	PieceOfCake.setEatenLayers(layers)
	clearUpperFloors(layers)
	if PieceOfCake.isFinished() then
		clearLayer()
		broadcast("The whole cake-tower has been eaten! Brutus The Baker will arrive at Cake Keep Isle after the next server save.")
	else
		regrow()
		broadcast("One layer of the cake-tower has been eaten!")
	end
	return true
end

-- Every 10 minutes in the first stage
---@return boolean the bridge was built now
function PieceOfCake.checkMaterial()
	if PieceOfCake.hasBridge() or PieceOfCake.getProgress("mass") < config.needed.mass or PieceOfCake.getProgress("base") < config.needed.base then
		return false
	end
	PieceOfCake.setBridge()
	removeGolems()
	PieceOfCake.openIsle()
	PieceOfCake.nextRound = os.time() + config.roundTime
	broadcast("The bridge to Cake Keep Isle, south of Cormaya, has been built! Come hungry and eat the cake!")
	return true
end

-- ---------------------------------------------------------------- start and clock

function PieceOfCake.start(now)
	if PieceOfCakeActive then
		PieceOfCake.keepEdition(now)
	end
	PieceOfCake.updateReward(now)
	if not PieceOfCakeActive and not PieceOfCake.reward then
		return
	end
	buildLibertyBayMachine()
	for _, city in ipairs(config.cities) do
		placeNpc(city.baker, city.npc)
		placeBook(city.book, "In the first stage cake golems attack the cities. Slay them and give the sweet and sugary substance to a baker next to a machine. But many of them also have to be lured alive into the machines, where they vanish. It is easier to kill them, so begin with the luring. When there is enough of both, a bridge is built south of Cormaya.")
	end
	if PieceOfCake.hasBridge() then
		PieceOfCake.openIsle()
	end
	if PieceOfCake.reward then
		placeNpc("Brutus The Baker", config.brutus)
	end
	PieceOfCake.nextCheck, PieceOfCake.nextRound = now + config.checkTime, now + config.roundTime
end

local lastRaid
function PieceOfCake.check(now)
	PieceOfCake.keepEdition(now)
	if not PieceOfCake.hasBridge() then
		-- on every hour after the server save, but not at the server save
		local date = os.date("*t", now)
		local hour = date.yday * 24 + date.hour
		if date.hour ~= Christmas.config.serverSave and date.min < 5 and lastRaid ~= hour then
			lastRaid = hour
			PieceOfCake.raid()
		end
		if now >= PieceOfCake.nextCheck then
			PieceOfCake.nextCheck = now + config.checkTime
			PieceOfCake.checkMaterial()
		end
	elseif not PieceOfCake.isFinished() and now >= PieceOfCake.nextRound then
		PieceOfCake.nextRound = now + config.roundTime
		PieceOfCake.endRound()
	end
end

local startup = GlobalEvent("PieceOfCakeStartup")
function startup.onStartup()
	PieceOfCake.start(os.time())
	return true
end
startup:register()

local clock = GlobalEvent("PieceOfCakeClock")
function clock.onThink()
	if PieceOfCakeActive then
		PieceOfCake.check(os.time())
	end
	return true
end
clock:interval(20 * 1000)
clock:register()

-- The 25% more regeneration of the reward, for those who are not hungry
local regeneration = GlobalEvent("PieceOfCakeRegeneration")
function regeneration.onThink()
	if not PieceOfCake.reward then
		return true
	end
	for _, player in ipairs(Game.getPlayers()) do
		if player:getCondition(CONDITION_REGENERATION, CONDITIONID_DEFAULT) then
			local vocation, slower = player:getVocation(), config.regenerationSlower
			local condition = Condition(CONDITION_REGENERATION, CONDITIONID_DEFAULT)
			condition:setParameter(CONDITION_PARAM_SUBID, 8700)
			condition:setParameter(CONDITION_PARAM_TICKS, 45 * 1000)
			condition:setParameter(CONDITION_PARAM_HEALTHGAIN, vocation:getHealthGainAmount())
			condition:setParameter(CONDITION_PARAM_HEALTHTICKS, vocation:getHealthGainTicks() * 1000 * slower)
			condition:setParameter(CONDITION_PARAM_MANAGAIN, vocation:getManaGainAmount())
			condition:setParameter(CONDITION_PARAM_MANATICKS, vocation:getManaGainTicks() * 1000 * slower)
			player:addCondition(condition)
		end
	end
	return true
end
regeneration:interval(20 * 1000)
regeneration:register()

-- ---------------------------------------------------------------- things to use and to step on

local bite = Action()
function bite.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not PieceOfCakeActive or not PieceOfCake.hasBridge() then
		return false
	end
	local food = player:getCondition(CONDITION_REGENERATION, CONDITIONID_DEFAULT)
	if food and math.floor(food:getTicks() / 1000) + config.biteFood >= config.maxFood then
		player:sendTextMessage(MESSAGE_FAILURE, "You are full.")
		return true
	end
	player:feed(config.biteFood)
	player:say("Yum.", TALKTYPE_MONSTER_SAY)
	fromPosition:sendMagicEffect(CONST_ME_CREAM)
	item:remove()
	return true
end
bite:id(GIANT_CAKE)
bite:register()

local base = MoveEvent()
function base.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if player and (PieceOfCakeActive or PieceOfCake.reward) then
		player:addAchievement("Cake Conqueror")
		if PieceOfCake.stickMass(player) then
			player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Some cake mass sticks to you. Bring it to a cake extraction machine.")
		end
	end
	return true
end
base:type("stepin")
for id = 12090, 12095 do
	base:id(id)
end
base:register()

---@return boolean the creature went into the machine
function PieceOfCake.stepOnGrille(creature, position)
	local city
	for _, info in ipairs(config.cities) do
		if inside(position, info.grille[1], info.grille[2]) then
			city = info
		end
	end
	if not city then
		return false
	end
	if creature:isPlayer() then
		local machines = PieceOfCake.feedMachine(creature, city.name)
		if machines then
			position:sendMagicEffect(CONST_ME_CREAM)
			local text = machines < #config.cities and "Go back to Cake Keep Isle for more." or "Return to Brutus The Baker for your reward."
			creature:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("The machine extracts the cake mass from you. You have fed %d of %d machines. %s", machines, #config.cities, text))
		end
		return machines ~= nil
	end
	if creature:getName() ~= config.monster or not PieceOfCakeActive or PieceOfCake.hasBridge() then
		return false
	end
	local id = creature:getId()
	PieceOfCake.add("base", 1)
	addEvent(function()
		local golem = Monster(id)
		if golem then
			golem:remove()
			position:sendMagicEffect(CONST_ME_CREAM)
		end
	end, 0)
	return true
end

local grille = MoveEvent()
function grille.onStepIn(creature, item, position, fromPosition)
	PieceOfCake.stepOnGrille(creature, position)
	return true
end
grille:type("stepin")
grille:id(4971)
grille:register()
