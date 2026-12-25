-- The Lightbearer: from the server save of November 11 to the one of November 15 ten basins have to stay lit. LightbearerActive comes
-- from the script of the event (data/json/eventscheduler/scripts). From the news of tibia.com and the fansites:
-- * a basin burns for 3 hours after the last torch; if a single one goes out, the world has failed
-- * Lucius, in the Magician Quarter of Yalahar, gives the magical torch; each character lights each basin once
-- * each light gives 1 to 3 midnight shards and calls the creatures of darkness of that basin
-- * with the ten basins lit until the end, the world has more shared experience and more life and mana leech until the end of November
-- * who lit one basin gets the silver trophy, shards and a brocade backpack; who lit all of them the golden trophy, a second backpack
--   and, once, a moon backpack; Santa Claus also gives them the Blazebringer. The second backpack rarely has a celestial torch
-- * Lucius pays 1000 gold for each midnight shard, without limit. After the success of the world he also gives experience, 300 for each
--   level of the character, for up to 80 shards a year; who lit no basin can trade too
-- * on the day of the success the Spirits of Light wander around the cities and heal
-- ASSUMED(15.40): the chance of the celestial torch, how many spirits each city has, the exact place of the basins (the sources only name the regions), how many creatures come, that the prizes ask for
-- the success of the world, and that Lucius leads to the hall of the prizes (officially by a wagon of Kazordoon).
Lightbearer = Lightbearer or {}
local Event = Lightbearer

Event.config = {
	torch = 9042,
	lit = 8524,
	out = 2114,
	burnTime = 3 * 60 * 60, -- seconds
	shard = 9615,
	shards = { 1, 3 },
	creatures = 5,
	partyBonus = 0.10,
	lifeLeech = 300, -- 3%
	manaLeech = 100, -- 1%
	lucius = Position(32836, 31130, 7),
	basins = {
		{ name = "Dwacatra", position = Position(32453, 31969, 10), monster = "Bride of Night" },
		{ name = "Hellgate", position = Position(32676, 31655, 10), monster = "Nightslayer" },
		{ name = "the Plains of Havoc", position = Position(32781, 32261, 7), monster = "Midnight Warrior" },
		{ name = "the Formorgar Glacier", position = Position(32155, 31131, 7), monster = "Bane of Light" },
		{ name = "the Tarpit Tomb", position = Position(33377, 32810, 8), monster = "Doomsday Cultist" },
		{ name = "Drefia", position = Position(32988, 32439, 9), monster = "Acolyte of Darkness" },
		{ name = "the Hero Cave", position = Position(33320, 31592, 10), monster = "Herald of Gloom" },
		{ name = "the Forbidden Lands", position = Position(32969, 32530, 7), monster = "Midnight Spawn" },
		{ name = "Ramoa", position = Position(31929, 32578, 10), monster = "Shadow Hound" },
		{ name = "the Magician Quarter", position = Position(32841, 31136, 8), monster = "Duskbringer" },
	},
	hall = {
		from = Position(32433, 31840, 12),
		to = Position(32449, 31859, 12),
		entrance = Position(32441, 31850, 12),
		statue = 9625,
		-- the mystic flame between the two rooms: { step, destination, the ten basins are needed }
		flames = {
			{ step = Position(32441, 31854, 12), destination = Position(32441, 31857, 12), all = true },
			{ step = Position(32441, 31856, 12), destination = Position(32441, 31852, 12) },
		},
		chests = { Position(32446, 31843, 12), Position(32434, 31845, 12), Position(32448, 31852, 12), Position(32436, 31853, 12) },
		innerChests = { Position(32437, 31856, 12), Position(32445, 31857, 12), Position(32437, 31858, 12) },
	},
	prizes = { golden = 9626, silver = 9627, brocade = 8860, moon = 9604, shards = 20, celestial = 49176, celestialChance = 1 }, -- chance in 100
	trade = { gold = 1000, experience = 300, limit = 80 }, -- for each midnight shard
	spirits = { name = "Spirit of Light", amount = 3, radius = 20, time = 24 * 60 * 60 },
	-- towns of the map that are not cities
	notCities = { ["Dawnport Tutorial"] = true, ["Dawnport"] = true, ["Island of Destiny"] = true, ["Event Room"] = true },
}

local config = Event.config

Event.quest = Event.quest or WorldQuest.new("lightbearer", {
	needed = 1, -- the ten basins until the end
	rewardTime = 15 * 24 * 60 * 60, -- the rest of November
})
local quest = Event.quest

function Event.hasFailed()
	return quest:store():get("failed") == true
end

local function burnsUntil(index)
	return quest:number("basin-" .. index)
end

local function setBasin(index, until_)
	quest:store():set("basin-" .. index, until_)
end

-- how many basins the character lit in this edition
function Event.countLit(player)
	local lit = 0
	for index = 1, #config.basins do
		lit = lit + (quest:getMark(player, "basin-" .. index) > 0 and 1 or 0)
	end
	return lit
end

function Event.canClaim(player, now)
	return not LightbearerActive and quest:isDone() and quest:canClaim(now) and Event.countLit(player) > 0
end

local function showBasins(id)
	for _, basin in ipairs(config.basins) do
		local tile = Tile(basin.position)
		local other = id == config.lit and config.out or config.lit
		local item = tile and tile:getItemById(other)
		if item then
			item:transform(id)
		elseif tile and not tile:getItemById(id) then
			Game.createItem(id, 1, basin.position)
		end
	end
end

function Event.start(now)
	local offline = now - quest:number("last-seen")
	if quest:keepEdition(now) then
		quest:store():set("failed", false)
		for index = 1, #config.basins do
			setBasin(index, now + config.burnTime)
		end
	else
		-- the flames wait while the server is off
		for index = 1, #config.basins do
			setBasin(index, burnsUntil(index) + offline)
		end
	end
	WorldQuest.placeNpc("Lucius", config.lucius)
	showBasins(Event.hasFailed() and config.out or config.lit)
end

function Event.finish(now)
	if quest:edition() > 0 and not Event.hasFailed() and not quest:isDone() then
		quest:add(1)
	end
	if quest:updateReward(now) or (quest:isDone() and quest:canClaim(now)) then
		WorldQuest.placeNpc("Lucius", config.lucius)
	end
	if Event.areSpiritsOut(now) then
		Event.placeSpirits()
	end
end

-- The first day of the reward of the world
function Event.areSpiritsOut(now)
	return quest.reward and now < quest:number("reward-until") - quest.config.rewardTime + config.spirits.time
end

function Event.placeSpirits()
	Event.spirits = {}
	for _, town in ipairs(Game.getTowns()) do
		if not config.notCities[town:getName()] then
			for _, id in ipairs(WorldQuest.placeMonsters(config.spirits.name, town:getTemplePosition(), config.spirits.amount, config.spirits.radius)) do
				table.insert(Event.spirits, id)
			end
		end
	end
end

function Event.removeSpirits()
	for _, id in ipairs(Event.spirits or {}) do
		local spirit = Monster(id)
		if spirit then
			spirit:remove()
		end
	end
	Event.spirits = nil
end

function Event.check(now)
	quest:keepEdition(now)
	if Event.hasFailed() then
		return
	end
	for index, basin in ipairs(config.basins) do
		if burnsUntil(index) <= now then
			quest:store():set("failed", true)
			showBasins(config.out)
			WorldQuest.broadcast("The basin of " .. basin.name .. " has gone out. Darkness has won: your world has failed!")
			return
		end
	end
end

function Event.basinAt(position)
	for index, basin in ipairs(config.basins) do
		if basin.position == position then
			return index, basin
		end
	end
end

---@return boolean the torch was used on a basin
function Event.light(player, position, now)
	local index, basin = Event.basinAt(position)
	if not index then
		return false
	end
	if not LightbearerActive or Event.hasFailed() then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "It is too late to light this basin.")
		return true
	end
	if quest:getMark(player, "basin-" .. index) > 0 then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have already lit the basin of " .. basin.name .. ".")
		return true
	end
	quest:setMark(player, "basin-" .. index, 1)
	setBasin(index, now + config.burnTime)
	position:sendMagicEffect(CONST_ME_HITBYFIRE)
	player:addItem(config.shard, math.random(config.shards[1], config.shards[2]))
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have lit the basin of " .. basin.name .. ". The darkness is not amused!")
	WorldQuest.placeMonsters(basin.monster, position, config.creatures, 3)
	return true
end

-- ---------------------------------------------------------------- prizes

---@return string message
function Event.useStatue(player, now)
	if not Event.canClaim(player, now) then
		return "Only the lightbearers of this year are honoured here."
	end
	if quest:getMark(player, "trophy") > 0 then
		return "You have already received your trophy."
	end
	local all = Event.countLit(player) == #config.basins
	local trophy = player:addItem(all and config.prizes.golden or config.prizes.silver, 1)
	if not trophy then
		return "You have no room for your trophy."
	end
	trophy:setAttribute(ITEM_ATTRIBUTE_DESCRIPTION, string.format("You read: %s helped to keep the fire basins burning and is one of the lightbearers of %s.", player:getName(), os.date("%Y", now)))
	quest:setMark(player, "trophy", 1)
	player:addAchievement("Keeper of the Flame")
	player:addAchievement("I Did My Part")
	if all then
		player:addAchievement("True Lightbearer")
	end
	return "Fafnar honours you as one of the lightbearers."
end

---@return string message
function Event.openChest(player, inner, now)
	if not Event.canClaim(player, now) or (inner and Event.countLit(player) < #config.basins) then
		return "The chest is empty."
	end
	local mark = inner and "inner-chest" or "chest"
	if quest:getMark(player, mark) > 0 then
		return "The chest is empty."
	end
	local backpack = Game.createItem(config.prizes.brocade, 1)
	local moon = inner and quest:getTotal(player, "moon") == 0
	if inner then
		if moon then
			backpack:addItem(config.prizes.moon, 1)
		end
		if math.random(100) <= config.prizes.celestialChance then
			backpack:addItem(config.prizes.celestial, 1)
		end
	else
		backpack:addItem(config.shard, config.prizes.shards)
	end
	if player:addItemEx(backpack) ~= RETURNVALUE_NOERROR then
		return "You have found a brocade backpack, but you have no room or capacity to take it."
	end
	quest:setMark(player, mark, 1)
	if moon then
		quest:addTotal(player, "moon", 1)
	end
	return "You have found a brocade backpack."
end

-- ---------------------------------------------------------------- trade of the midnight shards

-- How many shards the character can trade now and what Lucius gives for them
---@return number shards, number experience
function Event.getExperienceOffer(player, now)
	if LightbearerActive or not quest:isDone() or not quest:canClaim(now) then
		return 0, 0
	end
	local left = config.trade.limit - quest:getMark(player, "shards-traded")
	local shards = math.max(0, math.min(left, player:getItemCount(config.shard)))
	return shards, shards * config.trade.experience * player:getLevel()
end

---@return boolean traded
function Event.tradeForExperience(player, now)
	local shards, experience = Event.getExperienceOffer(player, now)
	if shards == 0 or not player:removeItem(config.shard, shards) then
		return false
	end
	quest:setMark(player, "shards-traded", quest:getMark(player, "shards-traded") + shards)
	player:addExperience(experience, true)
	return true
end

---@return boolean traded
function Event.tradeForGold(player)
	local shards = player:getItemCount(config.shard)
	if shards == 0 or not player:removeItem(config.shard, shards) then
		return false
	end
	player:addMoney(shards * config.trade.gold)
	return true
end

-- Leech of the reward of the world
function Event.bless(player)
	if not quest.reward then
		return
	end
	local condition = Condition(CONDITION_ATTRIBUTES, CONDITIONID_DEFAULT)
	condition:setParameter(CONDITION_PARAM_SUBID, 8701)
	condition:setParameter(CONDITION_PARAM_TICKS, 60 * 1000)
	condition:setParameter(CONDITION_PARAM_SKILL_LIFE_LEECH_CHANCE, 100)
	condition:setParameter(CONDITION_PARAM_SKILL_LIFE_LEECH_AMOUNT, config.lifeLeech)
	condition:setParameter(CONDITION_PARAM_SKILL_MANA_LEECH_CHANCE, 100)
	condition:setParameter(CONDITION_PARAM_SKILL_MANA_LEECH_AMOUNT, config.manaLeech)
	player:addCondition(condition)
end

-- ---------------------------------------------------------------- events of the server

local startup = GlobalEvent("LightbearerStartup")
function startup.onStartup()
	if LightbearerActive then
		Event.start(os.time())
	else
		Event.finish(os.time())
	end
	return true
end
startup:register()

local clock = GlobalEvent("LightbearerClock")
function clock.onThink()
	if LightbearerActive then
		Event.check(os.time())
	elseif quest.reward then
		for _, player in ipairs(Game.getPlayers()) do
			Event.bless(player)
		end
	end
	if Event.spirits and not Event.areSpiritsOut(os.time()) then
		Event.removeSpirits()
	end
	return true
end
clock:interval(30 * 1000)
clock:register()

local torch = Action()
function torch.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	return Event.light(player, toPosition, os.time())
end
torch:id(config.torch)
torch:register()

local statue = Action()
function statue.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, Event.useStatue(player, os.time()))
	return true
end
statue:id(config.hall.statue)
statue:register()

local function chest(positions, inner)
	local action = Action()
	function action.onUse(player, item, fromPosition, target, toPosition, isHotkey)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, Event.openChest(player, inner, os.time()))
		return true
	end
	for _, position in ipairs(positions) do
		action:position(position)
	end
	action:register()
end
chest(config.hall.chests, false)
chest(config.hall.innerChests, true)

local flame = MoveEvent()
function flame.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return true
	end
	for _, passage in ipairs(config.hall.flames) do
		if passage.step == position then
			if passage.all and (Event.countLit(player) < #config.basins or not Event.canClaim(player, os.time())) then
				player:teleportTo(fromPosition, true)
				player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Only those who have lit all ten basins may pass.")
			else
				player:teleportTo(passage.destination)
				passage.destination:sendMagicEffect(CONST_ME_TELEPORT)
			end
		end
	end
	return true
end
flame:type("stepin")
for _, passage in ipairs(config.hall.flames) do
	flame:position(passage.step)
end
flame:register()
