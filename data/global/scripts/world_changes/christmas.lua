-- Christmas. ChristmasActive comes from the script of the event (data/json/eventscheduler/scripts).
-- From the wikis: Santa Claus and a Messenger of Santa stay in every main city from December 12 to 31, and from the server save of
-- December 20 to the one of December 28 the Grynch Clan Goblins invade every city every day, in three spawns.
-- ASSUMED(15.40): the hours of the invasions, the number of goblins in each spawn and how long they stay.
Christmas = Christmas or {}
local Event = Christmas

Event.config = {
	-- "center" is where the streets of the city are searched; without it the clan does not come
	-- (it never invades Farmine, Gray Beach and Roshamuul)
	cities = {
		{ name = "Ab'Dendriel", santa = Position(32656, 31661, 8), center = Position(32732, 31634, 7) },
		{ name = "Ankrahmun", santa = Position(33068, 32882, 6), center = Position(33148, 32832, 7) },
		{ name = "Carlin", santa = Position(32315, 31839, 8), center = Position(32360, 31782, 7) },
		{ name = "Darashia", santa = Position(33235, 32482, 7), center = Position(33235, 32482, 7) },
		{ name = "Edron", santa = Position(33192, 31814, 7), center = Position(33192, 31814, 7) },
		{ name = "Farmine", santa = Position(32997, 31539, 10) },
		{ name = "Gray Beach", santa = Position(33448, 31317, 8) },
		{ name = "Kazordoon", santa = Position(32637, 31894, 9), center = Position(32637, 31894, 9) },
		{ name = "Liberty Bay", santa = Position(32319, 32838, 7), center = Position(32319, 32838, 7) },
		{ name = "Port Hope", santa = Position(32622, 32756, 7), center = Position(32622, 32756, 7) },
		{ name = "Rathleton", santa = Position(33612, 31898, 6), center = Position(33594, 31899, 6) },
		{ name = "Svargrond", santa = Position(32245, 31143, 7), center = Position(32245, 31143, 7) },
		{ name = "Thais", santa = Position(32362, 32209, 7), center = Position(32369, 32241, 7) },
		{ name = "Venore", santa = Position(32914, 32078, 9), center = Position(32958, 32072, 6) },
		{ name = "Yalahar", santa = Position(32809, 31249, 7), center = Position(32824, 31218, 7) },
	},
	invasion = {
		monster = "Grynch Clan Goblin",
		firstDay = 20,
		lastDay = 28, -- until the server save of this day
		radius = 40, -- tiles around the center
		amount = 25, -- goblins in each spawn
		stay = 60 * 60, -- seconds
		-- seconds after the start, and the message of that moment
		stages = {
			{ time = 0, message = "Goblins of the infamous Grynch Clan are invading %s to steal all presents, beware!" },
			{ time = 2 * 60, message = "The Goblins sometimes have stolen presents with them! Confiscate them!" },
			{ time = 3 * 60, message = "Return the stolen presents to Ruprecht on Vega at Santa's home for a reward." },
		},
	},
	serverSave = 6, -- hour of the start and of the end of the events of the calendar
}

local config = Event.config
local DAY = 24 * 60 * 60

local function placeNpc(name, position)
	local npc = Game.createNpc(name, position)
	if not npc then
		logger.warn("[Christmas] could not create {} at {}", name, position)
		return
	end
	npc:setMasterPos(npc:getPosition())
end

function Event.placeSanta()
	for _, city in ipairs(config.cities) do
		placeNpc("Santa Claus", city.santa)
		placeNpc("Messenger of Santa", city.santa)
	end
end

-- Tiles of the streets: reached on foot from the center, on the same floor, out of houses and protection zones
function Event.streets(city)
	if city.streets then
		return city.streets
	end
	local center, radius = city.center, config.invasion.radius
	local streets, seen, queue, first = {}, { [center.x * 65536 + center.y] = true }, { center }, 1
	while queue[first] do
		local position = queue[first]
		first = first + 1
		local tile = Tile(position)
		if not tile:hasFlag(TILESTATE_PROTECTIONZONE) and not tile:getHouse() then
			streets[#streets + 1] = position
		end
		for _, step in ipairs({ { 0, -1 }, { 1, 0 }, { 0, 1 }, { -1, 0 } }) do
			local x, y = position.x + step[1], position.y + step[2]
			local key = x * 65536 + y
			if not seen[key] and math.abs(x - center.x) <= radius and math.abs(y - center.y) <= radius then
				seen[key] = true
				local nextTile = Tile(x, y, center.z)
				if nextTile and nextTile:getGround() and not nextTile:hasFlag(TILESTATE_BLOCKSOLID) and not nextTile:hasFlag(TILESTATE_FLOORCHANGE) then
					queue[#queue + 1] = Position(x, y, center.z)
				end
			end
		end
	end
	city.streets = streets
	return streets
end

local function spawnGoblins(city, goblins)
	local streets = Event.streets(city)
	for _ = 1, config.invasion.amount do
		local position = streets[math.random(#streets)]
		local goblin = position and Game.createMonster(config.invasion.monster, position)
		if goblin then
			goblins[#goblins + 1] = goblin:getId()
		end
	end
end

function Event.invade(city)
	if city.goblins or #Event.streets(city) == 0 then
		return false
	end
	local goblins = {}
	city.goblins = goblins
	logger.info("[Christmas] the Grynch Clan invades {}", city.name)
	for _, stage in ipairs(config.invasion.stages) do
		addEvent(function()
			Game.broadcastMessage(string.format(stage.message, city.name), MESSAGE_EVENT_ADVANCE)
			spawnGoblins(city, goblins)
		end, stage.time * 1000)
	end
	addEvent(function()
		city.goblins = nil
		for _, id in ipairs(goblins) do
			local goblin = Monster(id)
			if goblin then
				goblin:getPosition():sendMagicEffect(CONST_ME_POFF)
				goblin:remove()
			end
		end
	end, config.invasion.stay * 1000)
	return true
end

-- Every city once in the day of this date, at equal times and in an order that changes with the day but not with a restart.
-- A day goes from one server save to the next one. Used by other events too (april_fools.lua).
---@return table list of { city, time }
function Event.cityOrder(date)
	local order = {}
	for _, city in ipairs(config.cities) do
		if city.center then
			order[#order + 1] = city
		end
	end
	local seed = date.year * 366 + date.yday
	for index = #order, 2, -1 do
		seed = (seed * 1103 + 12345) % 1048576
		local other = math.floor(seed / 64) % index + 1
		order[index], order[other] = order[other], order[index]
	end
	local save = os.time({ year = date.year, month = date.month, day = date.day, hour = config.serverSave })
	local plan, gap = {}, math.floor(DAY / #order / 60) * 60
	for index, city in ipairs(order) do
		plan[index] = { city = city, time = save + 10 * 60 + (index - 1) * gap }
	end
	return plan
end

function Event.plan(now)
	local date = os.date("*t", now - config.serverSave * 60 * 60)
	if not (date.month == 12 and date.day >= config.invasion.firstDay and date.day < config.invasion.lastDay) then
		return {}
	end
	return Event.cityOrder(date)
end

local function raidName(city)
	return "Grynch Clan " .. city.name
end

function Event.check(now)
	for _, invasion in ipairs(Event.plan(now)) do
		local city, late = invasion.city, now - invasion.time
		-- the Cyclopedia map tells about the raids of the next hour
		CyclopediaMap.eventRaids[raidName(city)] = {
			position = city.center,
			monsters = { config.invasion.monster },
			running = city.goblins ~= nil,
			startsAt = late < 0 and invasion.time or nil,
		}
		if late >= 0 and late < 5 * 60 and city.lastInvasion ~= invasion.time then
			city.lastInvasion = invasion.time
			Event.invade(city)
		end
	end
end

local startup = GlobalEvent("ChristmasStartup")
function startup.onStartup()
	if ChristmasActive then
		Event.placeSanta()
	end
	return true
end
startup:register()

local invasions = GlobalEvent("ChristmasInvasions")
function invasions.onThink()
	if ChristmasActive then
		Event.check(os.time())
	end
	return true
end
invasions:interval(20 * 1000)
invasions:register()
