-- Spring into Life: from the server save of April 16 to the one of April 24. SpringIntoLifeActive comes from the script of the event
-- (data/json/eventscheduler/scripts). From the fansites: hidden nests in and around fourteen cities give a surprise nest, rabbits
-- drop coloured eggs, dragon's nests in the lairs hatch young dragons, and Dragon Hatchlings give 25% more experience.
-- The places of the hidden nests are the ones of the wiki. ASSUMED(15.40): one nest for each city at a time and its hour, the
-- places of the dragon's nests and how fast they hatch, and the chance of the eggs.
SpringIntoLife = SpringIntoLife or {}
local Event = SpringIntoLife

Event.config = {
	experience = 1.25,
	monster = "Dragon Hatchling",
	surpriseNest = 14759,
	nestTime = 60 * 60, -- seconds
	dragonNest = 14757,
	hatchTime = 5 * 60, -- seconds
	hatchlings = 3, -- alive for each nest
	eggs = { 6541, 6542, 6543, 6544, 6545 },
	eggChance = 5000,
	cities = {
		{ name = "Ab'Dendriel", Position(32732, 31639, 7), Position(32703, 31700, 7), Position(32622, 31630, 7), Position(32603, 31670, 7), Position(32694, 31584, 7) },
		{ name = "Ankrahmun", Position(33059, 32837, 5), Position(33147, 32866, 4), Position(33065, 32889, 7), Position(33103, 32840, 3), Position(33170, 32814, 3) },
		{ name = "Darashia", Position(33210, 32453, 1), Position(33226, 32423, 7), Position(33229, 32395, 7), Position(33229, 32478, 7), Position(33202, 32395, 7) },
		{ name = "Edron", Position(33188, 31857, 7), Position(33240, 31876, 7), Position(33219, 31925, 7), Position(33271, 31806, 6), Position(33298, 31750, 7) },
		{ name = "Liberty Bay", Position(32317, 32844, 5), Position(32298, 32878, 3), Position(32384, 32802, 7), Position(32260, 32893, 7), Position(32330, 32755, 6) },
		{ name = "Thais", Position(32364, 32180, 4), Position(32375, 32205, 7), Position(32293, 32247, 7), Position(32428, 32268, 5), Position(32310, 32265, 7) },
		{ name = "Venore", Position(32893, 32013, 7), Position(32975, 32039, 7), Position(32943, 32080, 7), Position(32916, 32066, 11), Position(32902, 32119, 5) },
		{ name = "Carlin", Position(32296, 31776, 7), Position(32303, 31814, 6), Position(32320, 31751, 0), Position(32392, 31806, 7), Position(32333, 31844, 7) },
		{ name = "Yalahar", Position(32809, 31185, 8), Position(32749, 31192, 7), Position(32739, 31187, 7), Position(32825, 31269, 6), Position(32786, 31225, 6) },
		{ name = "Kazordoon", Position(32578, 31984, 9), Position(32648, 31911, 3), Position(32636, 31926, 4), Position(32630, 31914, 2), Position(32629, 31889, 8) },
		{ name = "Svargrond", Position(32256, 31081, 6), Position(32199, 31159, 7), Position(32244, 31191, 7), Position(32324, 31103, 7), Position(32221, 31097, 7) },
		{ name = "Fibula", Position(32194, 32469, 7), Position(32135, 32430, 7), Position(32199, 32359, 7), Position(32211, 32411, 7), Position(32161, 32383, 7) },
		{ name = "Port Hope", Position(32552, 32777, 7), Position(32582, 32741, 4), Position(32678, 32763, 7), Position(32611, 32772, 7), Position(32537, 32813, 7) },
		{ name = "Cormaya", Position(33314, 31950, 7), Position(33266, 32040, 7), Position(33328, 32026, 7), Position(33359, 32026, 7), Position(33359, 31974, 7) },
	},
	lairs = {
		Position(32280, 32470, 10),
		Position(32047, 32592, 9),
		Position(33075, 32643, 7),
		Position(32583, 31802, 11),
		Position(32743, 31268, 11),
		Position(33242, 31271, 7),
		Position(33008, 32650, 7),
		Position(32790, 31262, 11),
	},
}

local config = Event.config

function Event.getExperienceFactor(name)
	return SpringIntoLifeActive and name == config.monster and config.experience or 1
end

-- The nest of a city moves every hour, whether somebody found it or not
function Event.hideNests()
	Event.nests = Event.nests or {}
	for index, city in ipairs(config.cities) do
		local old = Event.nests[index]
		local tile = old and Tile(old)
		local item = tile and tile:getItemById(config.surpriseNest)
		if item then
			item:remove()
		end
		local position = city[math.random(#city)]
		Event.nests[index] = Game.createItem(config.surpriseNest, 1, position) and position
	end
end

function Event.hatch()
	Event.young = Event.young or {}
	for index, position in ipairs(config.lairs) do
		local alive = {}
		for _, id in ipairs(Event.young[index] or {}) do
			if Monster(id) then
				alive[#alive + 1] = id
			end
		end
		if #alive < config.hatchlings then
			alive[#alive + 1] = WorldQuest.placeMonsters(config.monster, position, 1, 1)[1]
		end
		Event.young[index] = alive
	end
end

function Event.check(now)
	if now >= (Event.nextNests or 0) then
		Event.nextNests = now + config.nestTime
		Event.hideNests()
	end
	if now >= (Event.nextHatch or 0) then
		Event.nextHatch = now + config.hatchTime
		Event.hatch()
	end
end

local startup = GlobalEvent("SpringIntoLifeStartup")
function startup.onStartup()
	if SpringIntoLifeActive then
		local loot = {}
		for index, egg in ipairs(config.eggs) do
			loot[index] = { id = egg, chance = config.eggChance }
		end
		WorldQuest.addLoot({ "Rabbit" }, loot)
		for _, position in ipairs(config.lairs) do
			Game.createItem(config.dragonNest, 1, position)
		end
	end
	return true
end
startup:register()

local clock = GlobalEvent("SpringIntoLifeClock")
function clock.onThink()
	if SpringIntoLifeActive then
		Event.check(os.time())
	end
	return true
end
clock:interval(20 * 1000)
clock:register()
