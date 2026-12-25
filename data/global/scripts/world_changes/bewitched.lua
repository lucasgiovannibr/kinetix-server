-- Bewitched: from the server save of June 21 to the one of June 25 the witches of the Green Claw Swamp brew against the banebringers.
-- BewitchedActive comes from the script of the event (data/json/eventscheduler/scripts). From the news of tibia.com and the fansites:
-- * the ingredient changes every 8 hours and the first one is always the lump of dirt; the cauldron needs 200 of each. They are laid
--   on the counters around it. Dry pieces of wood go on the slide of the cauldron
-- * everything gives favour points, which Minzy trades for potions and, once a year, for a raven. They stay for the next years
-- * bane bringers come in waves, sometimes with the Bane Lord
-- * if no ingredient was missing, the world has 50% more experience for 10 days
-- ASSUMED(15.40): the hours and size of the waves, the chance of the Bane Lord, that wood is not needed for the success, and the
-- place of Minzy on the raft.
Bewitched = Bewitched or {}
local Event = Bewitched

Event.config = {
	perPhase = 200, -- lower it for a world with few players
	phaseTime = 8 * 60 * 60, -- seconds
	phases = 12, -- four days
	-- item, name, favour points
	ingredients = {
		{ 9692, "lump of dirt", 5 },
		{ 11539, "goblin ear", 5 },
		{ 8031, "spider fangs", 5 },
		{ 5894, "bat wing", 10 },
		{ 10301, "centipede leg", 10 },
		{ 9651, "scorpion tail", 10 },
		{ 17461, "marsh stalker beak", 10 },
		{ 11472, "minotaur horn", 15 },
		{ 10281, "tarantula egg", 15 },
		{ 10315, "sulphurous stone", 15 },
		{ 18925, "lancet", 15 },
		{ 11512, "small flask of eyedrops", 15 },
	},
	wood = 11982,
	woodPoints = 1,
	slides = { 12023, 12139 },
	counters = { 2320, 2321 },
	raft = { from = Position(32726, 31930, 12), to = Position(32740, 31940, 12) },
	minzy = Position(32734, 31936, 12),
	waves = { position = Position(32733, 31945, 13), radius = 8, amount = 6, pause = { 30 * 60, 60 * 60 }, lordChance = 10 },
	bewitcher = 750,
	ravenCost = 1000,
	ravens = { white = 30373, grey = 30372, black = 30371 },
	potions = {
		{ "ultimate mana", 23373, 37 },
		{ "great mana", 238, 12 },
		{ "strong mana", 237, 8 },
		{ "mana", 268, 5 },
		{ "supreme health", 23375, 51 },
		{ "ultimate health", 7643, 31 },
		{ "great health", 239, 19 },
		{ "strong health", 236, 10 },
		{ "health", 266, 5 },
		{ "ultimate spirit", 23374, 35 },
		{ "great spirit", 7642, 19 },
	},
}

local config = Event.config

Event.quest = Event.quest or WorldQuest.new("bewitched", {
	needed = config.phases,
	rewardTime = 10 * 24 * 60 * 60,
	experience = 1.5,
})
local quest = Event.quest

-- the phase from 1 on, nil after the last one
function Event.phase(now)
	local phase = math.floor((now - quest:number("start")) / config.phaseTime) + 1
	return phase >= 1 and phase <= config.phases and phase or nil
end

function Event.ingredient(phase)
	if phase == 1 then
		return config.ingredients[1]
	end
	local key = "ingredient-" .. phase
	local index = quest:number(key)
	if index == 0 then
		index = math.random(#config.ingredients)
		quest:store():set(key, index)
	end
	return config.ingredients[index]
end

-- how many are in the cauldron in this phase
function Event.brewed(phase)
	return quest:number("brewed-" .. phase)
end

function Event.getFavour(player)
	return quest:getTotal(player, "favour")
end

local function addFavour(player, points)
	quest:addTotal(player, "favour", points)
	if quest:addTotal(player, "favour-earned", points) >= config.bewitcher then
		player:addAchievement("Bewitcher")
	end
	player:addAchievement("I Did My Part")
end

-- { amount, achievement }
local ingredientAchievements = { { 1, "Witches Lil' Helper" }, { 50, "Banebringers' Bane" }, { 500, "Honorary Witch" } }
local woodAchievements = { { 1, "Fire Lighter" }, { 100, "Fire Devil" }, { 500, "Pyromaniac" } }

local function award(player, achievements, total)
	for _, achievement in ipairs(achievements) do
		if total >= achievement[1] then
			player:addAchievement(achievement[2])
		end
	end
end

---@return number how many the cauldron took
function Event.brew(player, itemId, count, now)
	local phase = BewitchedActive and Event.phase(now)
	if not phase then
		return 0
	end
	local ingredient = Event.ingredient(phase)
	if ingredient[1] ~= itemId then
		return 0
	end
	local before = Event.brewed(phase)
	local taken = math.min(count, config.perPhase - before)
	if taken <= 0 then
		return 0
	end
	quest:store():set("brewed-" .. phase, before + taken)
	addFavour(player, taken * ingredient[3])
	award(player, ingredientAchievements, quest:addTotal(player, "ingredients", taken))
	if before + taken >= config.perPhase then
		quest:add(1)
		WorldQuest.broadcast("The witches have enough of the " .. ingredient[2] .. " for their brew.")
	end
	return taken
end

function Event.burn(player)
	addFavour(player, config.woodPoints)
	award(player, woodAchievements, quest:addTotal(player, "wood", 1))
end

---@return string message
function Event.buyPotions(player, potion, amount)
	local cost = potion[3] * amount
	if Event.getFavour(player) < cost then
		return "You do not have enough favour for that."
	end
	if not player:addItem(potion[2], amount, false) then
		return "You have no room for that."
	end
	quest:addTotal(player, "favour", -cost)
	return "Here you are, dear."
end

---@return string message
function Event.buyRaven(player, colour, year)
	if quest:getTotal(player, "raven-year") == year then
		return "Only one raven each year, dear."
	end
	if Event.getFavour(player) < config.ravenCost then
		return "You do not have enough favour for that."
	end
	if not player:addItem(config.ravens[colour], 1, false) then
		return "You have no room for that."
	end
	quest:addTotal(player, "favour", -config.ravenCost)
	quest:playerStore(player):set("raven-year", year)
	return "Take good care of it, dear."
end

-- Ingredients laid on the counters
WorldQuest.onItemMoved(function(player, item, count, position)
	if not BewitchedActive or not position:isInRange(config.raft.from, config.raft.to) then
		return false
	end
	local tile, counter = Tile(position), false
	for _, id in ipairs(config.counters) do
		counter = counter or (tile and tile:getItemById(id) ~= nil)
	end
	if not counter then
		return false
	end
	local itemId = item:getId()
	local taken = Event.brew(player, itemId, count, os.time())
	if taken > 0 then
		position:sendMagicEffect(CONST_ME_MAGIC_GREEN)
		item:remove(taken)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "The witches are pleased. Your current favour is " .. Event.getFavour(player) .. ".")
		return true
	end
	return false
end)

local function announce(phase)
	WorldQuest.broadcast("The witches of the Green Claw Swamp need " .. config.perPhase .. " times this for their brew: " .. Event.ingredient(phase)[2] .. ".")
end

local function plan(now)
	Event.nextWave = now + math.random(config.waves.pause[1], config.waves.pause[2])
end

function Event.wave()
	local waves = config.waves
	WorldQuest.broadcast("Bane bringers are attacking the witches of the Green Claw Swamp!")
	WorldQuest.placeMonsters("Bane Bringer", waves.position, waves.amount, waves.radius)
	if math.random(100) <= waves.lordChance then
		WorldQuest.placeMonsters("Bane Lord", waves.position, 1, waves.radius)
	end
end

function Event.check(now)
	quest:keepEdition(now)
	local phase = Event.phase(now)
	if not phase then
		return
	end
	if Event.lastPhase ~= phase then
		Event.lastPhase = phase
		announce(phase)
	end
	if not Event.nextWave then
		plan(now)
	elseif now >= Event.nextWave then
		plan(now)
		Event.wave()
	end
end

function Event.start(now)
	if quest:keepEdition(now) then
		quest:store():set("start", now)
		for phase = 1, config.phases do
			quest:store():set("ingredient-" .. phase, 0)
			quest:store():set("brewed-" .. phase, 0)
		end
	end
end

-- ---------------------------------------------------------------- events of the server

local startup = GlobalEvent("BewitchedStartup")
function startup.onStartup()
	WorldQuest.placeNpc("Minzy", config.minzy)
	if BewitchedActive then
		Event.start(os.time())
	else
		quest:updateReward(os.time())
	end
	return true
end
startup:register()

local clock = GlobalEvent("BewitchedClock")
function clock.onThink()
	if BewitchedActive then
		Event.check(os.time())
	end
	return true
end
clock:interval(20 * 1000)
clock:register()

-- Wood burns all the year
local wood = Action()
function wood.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not target or not target:isItem() or not table.contains(config.slides, target:getId()) then
		return false
	end
	item:remove(1)
	toPosition:sendMagicEffect(CONST_ME_HITBYFIRE)
	Event.burn(player)
	return true
end
wood:id(config.wood)
wood:register()
