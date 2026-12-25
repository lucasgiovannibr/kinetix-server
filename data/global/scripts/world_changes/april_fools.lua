-- April's Fools. AprilFoolsActive comes from the script of the event (data/json/eventscheduler/scripts).
-- From the wiki: from the server save of April 1 to the one of April 15 the undead jesters raid almost every city once a day, in
-- waves for about 5 minutes. The cities, their streets and the daily order are the ones of the Christmas invasions.
-- ASSUMED(15.40): the hours of the raids, the number of jesters in each wave and how long they stay.
AprilFools = AprilFools or {}
local Event = AprilFools

Event.config = {
	monster = "Undead Jester",
	message = "Oh no! %s beware! All bad entertainers are returning from their graves to haunt their audience once again!",
	skip = { ["Rathleton"] = true }, -- not in the list of the wiki
	waves = 6,
	interval = 60, -- seconds between the waves
	amount = 8, -- jesters in each wave
	stay = 60 * 60, -- seconds
	hoaxette = Position(32369, 32215, 7),
}

local config = Event.config
-- { [city name] = { ids of the jesters } } while the raid lasts, and the time of the last raid of each city
Event.raids = Event.raids or {}
local lastRaid = {}

function Event.raid(city)
	local streets = Christmas.streets(city)
	if Event.raids[city.name] or #streets == 0 then
		return false
	end
	local jesters = {}
	Event.raids[city.name] = jesters
	logger.info("[AprilFools] undead jesters raid {}", city.name)
	Game.broadcastMessage(string.format(config.message, city.name), MESSAGE_EVENT_ADVANCE)
	for wave = 0, config.waves - 1 do
		addEvent(function()
			for _ = 1, config.amount do
				local jester = Game.createMonster(config.monster, streets[math.random(#streets)])
				if jester then
					jesters[#jesters + 1] = jester:getId()
				end
			end
		end, wave * config.interval * 1000)
	end
	addEvent(function()
		Event.raids[city.name] = nil
		for _, id in ipairs(jesters) do
			local jester = Monster(id)
			if jester then
				jester:getPosition():sendMagicEffect(CONST_ME_POFF)
				jester:remove()
			end
		end
	end, config.stay * 1000)
	return true
end

function Event.check(now)
	for _, raid in ipairs(Christmas.cityOrder(os.date("*t", now - Christmas.config.serverSave * 60 * 60))) do
		local city, late = raid.city, now - raid.time
		if not config.skip[city.name] then
			-- the Cyclopedia map tells about the raids of the next hour
			CyclopediaMap.eventRaids[config.monster .. " " .. city.name] = {
				position = city.center,
				monsters = { config.monster },
				running = Event.raids[city.name] ~= nil,
				startsAt = late < 0 and raid.time or nil,
			}
			if late >= 0 and late < 5 * 60 and lastRaid[city.name] ~= raid.time then
				lastRaid[city.name] = raid.time
				Event.raid(city)
			end
		end
	end
end

-- Hoaxette walks around the crossroads of Thais in the whole month, longer than the event of the calendar
local startup = GlobalEvent("AprilFoolsStartup")
function startup.onStartup()
	if os.date("*t").month == 4 then
		Event.placeHoaxette()
	end
	return true
end
startup:register()

function Event.placeHoaxette()
	local npc = Game.createNpc("Hoaxette", config.hoaxette)
	if npc then
		npc:setMasterPos(npc:getPosition())
	else
		logger.warn("[AprilFools] could not create Hoaxette at {}", config.hoaxette)
	end
end

local raids = GlobalEvent("AprilFoolsRaids")
function raids.onThink()
	if AprilFoolsActive then
		Event.check(os.time())
	end
	return true
end
raids:interval(20 * 1000)
raids:register()
