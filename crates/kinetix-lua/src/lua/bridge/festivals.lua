-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- The events of the year. What they change begins and ends at their hour; their
-- scripts are only read when the server starts, as those of Canary expect.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

local festivals = {}
local year = {}
local CHECK_EVERY = 60 * 1000

local function usual()
	return {
		experience = 100, skill = 100, loot = 100, boss_loot = 100, births = 100, forge = 100, boss_wait = 100,
		double_bestiary = false, double_bosstiary = false, fast_exercise = false,
	}
end
local today = usual()

-- Those that last at a moment.
local function lasting(now)
	local found = {}
	for _, festival in ipairs(year) do
		if now >= os.time(festival.from) and now <= os.time(festival.till) then
			found[#found + 1] = festival
		end
	end
	return found
end

-- Different changes to the same thing go together; the same one counts once.
local function together(found)
	local all, seen = usual(), {}
	for _, festival in ipairs(found) do
		for name, value in pairs(festival.changes) do
			local key = name .. tostring(value)
			if type(value) == "boolean" then
				all[name] = all[name] or value
			elseif value ~= 100 and not seen[key] then
				seen[key] = true
				all[name] = math.min(math.floor(all[name] * value / 100), 0xFFFF)
			end
		end
	end
	return all
end

local function apply(all)
	-- A party of the anniversary may have changed it meanwhile.
	SCHEDULE_EXP_RATE = math.floor((SCHEDULE_EXP_RATE or 100) * all.experience / math.max(1, today.experience) + 0.5)
	SCHEDULE_SKILL_RATE, SCHEDULE_LOOT_RATE = all.skill, all.loot
	SCHEDULE_BOSS_LOOT_RATE, SCHEDULE_SPAWN_RATE = all.boss_loot, all.births
	today = all
	native.set_event_experience(math.min(SCHEDULE_EXP_RATE, 0xFFFF))
	native.celebrate(
		{ all.skill, all.loot, all.boss_loot, all.births, all.forge },
		all.double_bestiary,
		all.double_bosstiary
	)
	-- Scripts ask here.
	local known = KV.scoped("eventscheduler")
	known:set("fast-exercise", all.fast_exercise or nil)
	known:set("double-bestiary", all.double_bestiary or nil)
	known:set("double-bosstiary", all.double_bosstiary or nil)
	known:set("boss-cooldown", all.boss_wait ~= 100 and all.boss_wait or nil)
	known:set("forge-chance", all.forge ~= 100 and all.forge or nil)
end

local names = ""

-- Looks at which ones last now.
function festivals.look(now)
	local found = lasting(now or os.time())
	local told = {}
	for index, festival in ipairs(found) do
		told[index] = festival.name
	end
	local line = table.concat(told, ", ")
	if line ~= names then
		names = line
		apply(together(found))
		logger.info("events of today: {}", line == "" and "none" or line)
	end
	return found
end

-- Reads the file and runs the scripts of those that last now.
function festivals.open(core, run)
	local folder = core .. "/json/eventscheduler"
	local source = native.read(folder .. "/events.json")
	if not source then
		return
	end
	local refused
	year, refused = native.festivals(source)
	for _, reason in ipairs(refused) do
		logger.warn("events.json: {}", reason)
	end
	local ran = {}
	for _, festival in ipairs(festivals.look()) do
		local script = festival.script
		if script and not ran[script] then
			ran[script] = true
			run(folder .. "/scripts/" .. script)
		end
	end
	-- What the world remembers from before is only there now.
	kinetix.listen("startup", function()
		names = nil
		festivals.look()
	end, festivals.look)
	kinetix.every(CHECK_EVERY, function()
		festivals.look()
	end, festivals.look)
end

EventsScheduler = {
	getEventSExp = function() return today.experience end,
	getEventSSkill = function() return today.skill end,
	getEventSLoot = function() return today.loot end,
	getEventSBossLoot = function() return today.boss_loot end,
	getSpawnMonsterSchedule = function() return today.births end,
	-- Puts the events of a moment to work, until the next look at the clock.
	look = festivals.look,
}
for _, run in pairs(EventsScheduler) do
	classes.own(run)
end

return festivals
