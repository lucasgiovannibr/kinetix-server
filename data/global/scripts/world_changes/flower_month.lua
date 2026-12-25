-- Flower Month: from the server save of June 1 to the one of July 1, Rosemarie stays in Port Hope and dryads come back to five forests.
-- FlowerMonthActive comes from the script of the event (data/json/eventscheduler/scripts).
-- From the fansites: a raid is announced, lasts one hour and has five waves, one every 15 minutes. There is no fixed hour.
-- ASSUMED(15.40): the exact place of Rosemarie and of each raid, the dryads of a wave and how often a raid starts.
FlowerMonth = FlowerMonth or {}
local Event = FlowerMonth

Event.config = {
	npc = { name = "Rosemarie", position = Position(32606, 32763, 7) },
	monster = "Dryad",
	waves = 5,
	waveTime = 15 * 60, -- seconds
	perWave = 6,
	radius = 12,
	pause = { 2 * 60 * 60, 5 * 60 * 60 }, -- seconds from the start of a raid to the start of the next one
	places = {
		{ name = "Ab'Dendriel", position = Position(32678, 31590, 7), message = "Dryads have returned to protect the northern forests near Ab'Dendriel." },
		{ name = "Carlin", position = Position(32373, 31636, 7), message = "Dryads have returned to protect the northern forests." },
		{ name = "Edron", position = Position(33161, 31688, 7), message = "Dryads have returned to protect the forest north of Edron." },
		{ name = "Tiquanda", position = Position(32763, 32749, 7), message = "Dryads have returned to protect the jungle of Tiquanda." },
		{ name = "Cormaya", position = Position(33204, 32007, 10), message = "Dryads have returned to protect their tree gardens underneath Cormaya." },
	},
}

local config = Event.config

function Event.plan(now)
	Event.nextRaid = now + math.random(config.pause[1], config.pause[2])
end

function Event.startRaid(place, now)
	Event.raid = { place = place, wave = 0, nextWave = now }
	WorldQuest.broadcast(place.message)
	Event.plan(now)
end

local function removeDryads()
	for _, id in ipairs(Event.monsters or {}) do
		local monster = Monster(id)
		if monster then
			monster:getPosition():sendMagicEffect(CONST_ME_POFF)
			monster:remove()
		end
	end
	Event.monsters = nil
end

function Event.check(now)
	if not Event.nextRaid then
		Event.plan(now)
	end
	local raid = Event.raid
	if not raid and now >= Event.nextRaid then
		Event.startRaid(config.places[math.random(#config.places)], now)
		raid = Event.raid
	end
	if not raid or now < raid.nextWave then
		return
	end

	local name = "Dryads " .. raid.place.name
	if raid.wave >= config.waves then
		removeDryads()
		CyclopediaMap.eventRaids[name] = nil
		Event.raid = nil
		return
	end
	raid.wave = raid.wave + 1
	raid.nextWave = raid.nextWave + config.waveTime
	Event.monsters = Event.monsters or {}
	for _, id in ipairs(WorldQuest.placeMonsters(config.monster, raid.place.position, config.perWave, config.radius)) do
		Event.monsters[#Event.monsters + 1] = id
	end
	CyclopediaMap.eventRaids[name] = { position = raid.place.position, monsters = { config.monster }, running = true }
end

local startup = GlobalEvent("FlowerMonthStartup")
function startup.onStartup()
	if FlowerMonthActive then
		WorldQuest.placeNpc(config.npc.name, config.npc.position)
	end
	return true
end
startup:register()

local clock = GlobalEvent("FlowerMonthClock")
function clock.onThink()
	if FlowerMonthActive then
		Event.check(os.time())
	end
	return true
end
clock:interval(20 * 1000)
clock:register()
