-- Annual Autumn Vintage, in October. VintageActive comes from the script of the event (data/json/eventscheduler/scripts).
-- From the news of tibia.com and the fansites:
-- * monsters lose bunches of winterberries. Emilie in Thais leads to the cellar those who have three of them, Gruffy leads back
-- * a character uses up to 10 bunches a day on the moulds. With 100 of them the vat is full and has to be trodden by walking on it;
--   squares that nobody treads go back after some time
-- * now and then the vat needs sugar, water from the fountains and somebody to kill the berrypests
-- * after 40 vats the world has, for 7 days, health, mana and spirit potions that are 33% better
-- * three successful years give the achievement Berry Picker
-- ASSUMED(15.40): the monsters with winterberries, the numbers of the second and third phase and most of the messages.
Vintage = Vintage or {}
local Event = Vintage

Event.config = {
	berry = 12252,
	neededBerries = 3, -- to enter the cellar
	perDay = 10,
	perVat = 100,
	-- Lower "needed" (vats) and "trodden" for a world with few players
	needed = 40,
	trodden = 0.9, -- part of the work in the vat that finishes it
	backwards = 0.03, -- squares that go back every 20 seconds
	breaks = { 1 / 3, 2 / 3 }, -- part of the work at which the vat needs sugar and water
	sugar = 10,
	water = 10,
	pests = 10,
	potionFactor = 1.33,
	years = 3,
	emilie = Position(32359, 32188, 7),
	gruffy = Position(32590, 31589, 8),
	cellar = Position(32588, 31588, 8),
	thais = Position(32360, 32190, 7),
	vat = { from = Position(32572, 31565, 8), to = Position(32593, 31586, 8) },
	-- from the whole berries to the juice; the numbers of the items are not in order
	stages = { 12254, 12253, 12255, 12256, 12257, 12258 },
	moulds = { 7815, 7816, 7817, 7818, 7819, 7820 },
	sugarHeaps = { 12274 },
	sugarItem = 12275,
	bucket = 2873,
	monsters = { "Bear", "Wolf", "Badger", "Boar", "Winter Wolf", "Polar Bear", "Swamp Troll", "Forest Fury" },
	berryChance = 5000,
}

local config = Event.config
local LAST = #config.stages
local stageOf = {}
for stage, id in ipairs(config.stages) do
	stageOf[id] = stage
end

Event.quest = Event.quest or WorldQuest.new("autumn-vintage", {
	needed = config.needed,
	rewardTime = 7 * 24 * 60 * 60,
})
local quest = Event.quest

-- the vat: { [key] = stage }, how many squares and how much work is done
Event.squares = Event.squares or {}
Event.count = Event.count or 0
Event.work = Event.work or 0

local function key(position)
	return position.x * 100000 + position.y
end

function Event.isTreading()
	return Event.treading == true
end

function Event.needsBreak()
	return Event.wants ~= nil
end

local function tell(message)
	for _, player in ipairs(Game.getSpectators(config.cellar, false, true, 40, 40, 40, 40)) do
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, message)
	end
end

local function setSquare(position, stage)
	local tile = Tile(position)
	local ground = tile and tile:getGround()
	if ground and stageOf[ground:getId()] then
		ground:transform(config.stages[stage])
	end
end

-- Finds the squares of the map once
function Event.findVat()
	Event.squares, Event.places, Event.count = {}, {}, 0
	for x = config.vat.from.x, config.vat.to.x do
		for y = config.vat.from.y, config.vat.to.y do
			local position = Position(x, y, config.vat.from.z)
			local tile = Tile(position)
			local ground = tile and tile:getGround()
			if ground and stageOf[ground:getId()] then
				Event.count = Event.count + 1
				Event.places[Event.count] = position
				Event.squares[key(position)] = LAST
			end
		end
	end
	Event.work = Event.count * (LAST - 1)
end

function Event.fillVat()
	for _, position in ipairs(Event.places) do
		Event.squares[key(position)] = 1
		setSquare(position, 1)
	end
	Event.work, Event.breaks, Event.wants = 0, 0, nil
	Event.treading = true
	tell("The vat is full! Tread the berries!")
end

function Event.share()
	return Event.count > 0 and Event.work / (Event.count * (LAST - 1)) or 0
end

-- ---------------------------------------------------------------- first phase

---@return number bunches that the character may still bring today
function Event.leftToday(player, now)
	local store = quest:playerStore(player)
	if now - (tonumber(store:get("day")) or 0) >= 24 * 60 * 60 then
		return config.perDay
	end
	return config.perDay - (tonumber(store:get("day-count")) or 0)
end

---@return string message, boolean the bunch was used
function Event.squish(player, now)
	if not VintageActive or quest:isDone() then
		return "The moulds are not used now.", false
	end
	if Event.isTreading() then
		return "The vat is full. Tread the berries first!", false
	end
	local left = Event.leftToday(player, now)
	if left <= 0 then
		return "You already delivered all of your winterberries for today.", false
	end
	local store = quest:playerStore(player)
	if left == config.perDay then
		store:set("day", now)
	end
	store:set("day-count", config.perDay - left + 1)
	Event.takePart(player)
	local berries = quest:number("berries") + 1
	quest:store():set("berries", berries)
	if berries >= config.perVat then
		Event.fillVat()
	end
	return "Squish!", true
end

function Event.takePart(player)
	if quest:getMark(player, "part") == 0 then
		quest:setMark(player, "part", 1)
	end
end

-- ---------------------------------------------------------------- second and third phase

function Event.checkVat()
	if not Event.isTreading() or Event.wants then
		return
	end
	local share, nextBreak = Event.share(), config.breaks[Event.breaks + 1]
	if nextBreak and share >= nextBreak then
		Event.breaks = Event.breaks + 1
		Event.wants = { sugar = config.sugar, water = config.water, pests = 0 }
		Event.pests = {}
		local center = Position(math.floor((config.vat.from.x + config.vat.to.x) / 2), math.floor((config.vat.from.y + config.vat.to.y) / 2), config.vat.from.z)
		for _, id in ipairs(WorldQuest.placeMonsters("Berrypest", center, config.pests, 9)) do
			local pest = Monster(id)
			if pest then
				pest:registerEvent("VintageBerrypestDeath")
				Event.wants.pests = Event.wants.pests + 1
				Event.pests[id] = true
			end
		end
		tell("The vat needs sugar and water. And there are berrypests in it!")
	elseif share >= config.trodden then
		Event.finishVat()
	end
end

function Event.finishVat()
	Event.treading = false
	for _, position in ipairs(Event.places) do
		Event.squares[key(position)] = LAST
		setSquare(position, LAST)
	end
	quest:store():set("berries", 0)
	if quest:add(1) then
		tell("Alright, you did it! Good stompin', everyone!")
	else
		tell("Good stompin'! Bring more winterberries for the next vat.")
	end
end

-- Somebody walked on a square of the vat
function Event.tread(player, position)
	local stage = Event.squares[key(position)]
	if not stage or not Event.isTreading() or Event.wants or stage >= LAST then
		return false
	end
	Event.squares[key(position)] = stage + 1
	Event.work = Event.work + 1
	setSquare(position, stage + 1)
	Event.takePart(player)
	Event.checkVat()
	return true
end

function Event.goBack()
	if not Event.isTreading() or Event.wants then
		return
	end
	for _ = 1, math.ceil(Event.count * config.backwards) do
		local position = Event.places[math.random(Event.count)]
		local stage = Event.squares[key(position)]
		if stage > 1 then
			Event.squares[key(position)] = stage - 1
			Event.work = Event.work - 1
			setSquare(position, stage - 1)
		end
	end
end

-- kind "sugar", "water" or "pests"
---@return boolean it was needed
function Event.give(kind)
	local wants = Event.wants
	if not wants or wants[kind] <= 0 then
		return false
	end
	wants[kind] = wants[kind] - 1
	if wants.sugar <= 0 and wants.water <= 0 and wants.pests <= 0 then
		Event.wants = nil
		tell("That tastes better! Go on treading!")
	end
	return true
end

-- A bucket on the vat; called by the script of the fluids
---@return boolean handled
function Event.pour(player, item, position)
	if not position or not Event.squares[key(position)] or position.z ~= config.vat.from.z then
		return false
	end
	if item.type ~= 1 then -- water
		player:sendTextMessage(MESSAGE_FAILURE, "You need water.")
	elseif Event.give("water") then
		item:transform(item.itemid, 0)
		position:sendMagicEffect(CONST_ME_WATERSPLASH)
		Event.takePart(player)
	else
		player:sendTextMessage(MESSAGE_FAILURE, "The vat does not need water now.")
	end
	return true
end

-- Sugar thrown into the vat
WorldQuest.onItemMoved(function(player, item, count, position)
	if item:getId() ~= config.sugarItem or position.z ~= config.vat.from.z or not Event.squares[key(position)] then
		return false
	end
	if Event.give("sugar") then
		position:sendMagicEffect(CONST_ME_POFF)
		item:remove(1)
		Event.takePart(player)
	end
	return true
end)

-- ---------------------------------------------------------------- reward

-- A successful year counts once for each character who took part, at the first login after it
function Event.rewardPlayer(player)
	if VintageActive or not quest:isDone() or quest:getMark(player, "part") == 0 or quest:getMark(player, "counted") > 0 then
		return
	end
	quest:setMark(player, "counted", 1)
	-- the event comes twice a year
	local year = tonumber(os.date("%Y", quest:number("last-seen")))
	if quest:getTotal(player, "last-year") ~= year then
		quest:addTotal(player, "last-year", year - quest:getTotal(player, "last-year"))
		if quest:addTotal(player, "years", 1) >= config.years then
			player:addAchievement("Berry Picker")
		end
	end
	player:addAchievement("I Did My Part")
end

-- ---------------------------------------------------------------- events of the server

local startup = GlobalEvent("VintageStartup")
function startup.onStartup()
	local now = os.time()
	if not VintageActive then
		quest:updateReward(now)
		return true
	end
	if quest:keepEdition(now) then
		quest:store():set("berries", 0)
	end
	Event.findVat()
	if quest:number("berries") >= config.perVat then
		Event.fillVat()
	end
	WorldQuest.placeNpc("Emilie", config.emilie)
	WorldQuest.placeNpc("Gruffy", config.gruffy)
	WorldQuest.addLoot(config.monsters, { { id = config.berry, chance = config.berryChance } })
	return true
end
startup:register()

local clock = GlobalEvent("VintageClock")
function clock.onThink()
	if VintageActive then
		quest:keepEdition(os.time())
		Event.goBack()
	end
	return true
end
clock:interval(20 * 1000)
clock:register()

local login = CreatureEvent("VintageLogin")
function login.onLogin(player)
	Event.rewardPlayer(player)
	return true
end
login:register()

local pestDeath = CreatureEvent("VintageBerrypestDeath")
function pestDeath.onDeath(creature)
	if Event.pests and Event.pests[creature:getId()] then
		Event.pests[creature:getId()] = nil
		Event.give("pests")
	end
	return true
end
pestDeath:register()

local berries = Action()
function berries.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not target or not target:isItem() or not table.contains(config.moulds, target:getId()) then
		return false
	end
	local message, used = Event.squish(player, os.time())
	if used then
		item:remove(1)
		player:say(message, TALKTYPE_MONSTER_SAY)
	else
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, message)
	end
	return true
end
berries:id(config.berry)
berries:register()

local heap = Action()
function heap.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not VintageActive then
		return false
	end
	if player:getItemCount(config.sugarItem) > 0 then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You already carry some sugar.")
	elseif player:addItem(config.sugarItem, 1, false) then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You take some sugar. Throw it into the vat.")
	end
	return true
end
heap:id(unpack(config.sugarHeaps))
heap:register()

local step = MoveEvent()
function step.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if player and VintageActive then
		Event.tread(player, position)
	end
	return true
end
step:type("stepin")
step:id(unpack(config.stages))
step:register()
