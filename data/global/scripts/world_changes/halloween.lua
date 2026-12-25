-- Halloween. HalloweenActive comes from the script of the event (data/json/eventscheduler/scripts).
-- From the wikis: from the server save of October 31 to the one of November 3, The Mutated Pumpkin appears every 4 hours in the
-- desert west of Darashia. For 30 minutes after its death, those who fought it reach its remains by a gate east of Darashia and use
-- an obsidian knife on them. The Halloween Hare walks around only on October 31.
-- ASSUMED(15.40): the exact positions and the text of the message about the death. The room behind the gate is not in the map, so the
-- remains lie where the gate should be.
Halloween = Halloween or {}
local Event = Halloween

Event.config = {
	pumpkin = {
		monster = "The Mutated Pumpkin",
		interval = 4 * 60 * 60,
		positions = {
			Position(33184, 32416, 7),
			Position(33152, 32432, 7),
			Position(33136, 32464, 7),
		},
		message = "Oh noes! It's a mutated pumpkin!",
	},
	remains = {
		item = 12816,
		position = Position(33278, 32428, 7),
		time = 30 * 60, -- seconds
		message = "The mutated pumpkin is dead! For 30 minutes, those who fought it find its remains east of Darashia.",
	},
	hare = {
		monster = "The Halloween Hare",
		positions = {
			Position(32650, 32060, 7), -- south of the Dwarven Bridge
			Position(32074, 32214, 7), -- Rookgaard, farm west of the temple
			Position(32118, 31874, 8), -- Dawnport, northeast
		},
	},
}

local config = Event.config

-- players who fought the last pumpkin and did not use the knife yet
Event.killers = Event.killers or {}

-- Day of the event, from 1 to 3, counted from one server save to the next one; and the time of that server save
---@return number|nil day, number|nil save
function Event.day(now)
	local hour = tonumber(configManager.getString(configKeys.GLOBAL_SERVER_SAVE_TIME):match("^(%d+)")) or 6
	local date = os.date("*t", now - hour * 60 * 60)
	local day
	if date.month == 10 and date.day == 31 then
		day = 1
	elseif date.month == 11 and date.day <= 2 then
		day = date.day + 1
	else
		return nil
	end
	return day, os.time({ year = date.year, month = date.month, day = date.day, hour = hour })
end

local function remove(id)
	local monster = id and Monster(id)
	if monster then
		monster:getPosition():sendMagicEffect(CONST_ME_POFF)
		monster:remove()
	end
end

-- The place changes with the hour but not with a restart
function Event.place(time)
	local positions = config.pumpkin.positions
	return positions[math.floor(time / config.pumpkin.interval) * 7 % 11 % #positions + 1]
end

function Event.spawnPumpkin(position)
	if Event.pumpkin and Monster(Event.pumpkin) then
		return false
	end
	local pumpkin = Game.createMonster(config.pumpkin.monster, position)
	if not pumpkin then
		logger.warn("[Halloween] could not create {} at {}", config.pumpkin.monster, position)
		return false
	end
	pumpkin:registerEvent("HalloweenPumpkinDeath")
	Event.pumpkin = pumpkin:getId()
	Game.broadcastMessage(config.pumpkin.message, MESSAGE_EVENT_ADVANCE)
	return true
end

function Event.closeRemains()
	local tile = Tile(config.remains.position)
	local item = tile and tile:getItemById(config.remains.item)
	if item then
		config.remains.position:sendMagicEffect(CONST_ME_POFF)
		item:remove()
	end
	Event.killers = {}
end

function Event.openRemains(killers)
	if Event.closing then
		stopEvent(Event.closing)
	end
	Event.closeRemains()
	Event.killers = killers
	Game.createItem(config.remains.item, 1, config.remains.position)
	Game.broadcastMessage(config.remains.message, MESSAGE_EVENT_ADVANCE)
	Event.closing = addEvent(function()
		Event.closing = nil
		Event.closeRemains()
	end, config.remains.time * 1000)
end

-- Each fighter uses the knife once for each pumpkin
---@return boolean
function Event.takePresent(player)
	if not Event.killers[player:getId()] then
		return false
	end
	Event.killers[player:getId()] = nil
	return true
end

function Event.check(now)
	local day, save = Event.day(now)
	local running = Event.pumpkin ~= nil and Monster(Event.pumpkin) ~= nil

	if day == 1 and not Event.hares then
		Event.hares = {}
		for _, position in ipairs(config.hare.positions) do
			local hare = Game.createMonster(config.hare.monster, position)
			if hare then
				Event.hares[#Event.hares + 1] = hare:getId()
			else
				logger.warn("[Halloween] could not create {} at {}", config.hare.monster, position)
			end
		end
	elseif day ~= 1 and Event.hares then
		for _, id in ipairs(Event.hares) do
			remove(id)
		end
		Event.hares = nil
	end

	if not day then
		if running then
			remove(Event.pumpkin)
		end
		Event.pumpkin = nil
		CyclopediaMap.eventRaids[config.pumpkin.monster] = nil
		return
	end

	local late = (now - save) % config.pumpkin.interval
	local start = now - late
	if late < 5 * 60 and Event.lastPumpkin ~= start then
		Event.lastPumpkin = start
		running = Event.spawnPumpkin(Event.place(start)) or running
	end

	-- the Cyclopedia map tells about the raids of the next hour
	local nextStart = start + config.pumpkin.interval
	local hasNext = Event.day(nextStart) ~= nil
	CyclopediaMap.eventRaids[config.pumpkin.monster] = (running or hasNext) and {
		position = Event.place(running and start or nextStart),
		monsters = { config.pumpkin.monster },
		running = running,
		startsAt = not running and nextStart or nil,
	} or nil
end

local death = CreatureEvent("HalloweenPumpkinDeath")
function death.onDeath(creature)
	local killers = {}
	for id in pairs(creature:getDamageMap()) do
		local fighter = Creature(id)
		local master = fighter and fighter:getMaster()
		killers[master and master:getId() or id] = true
	end
	Event.pumpkin = nil
	Event.openRemains(killers)
	return true
end
death:register()

local clock = GlobalEvent("HalloweenClock")
function clock.onThink()
	if HalloweenActive then
		Event.check(os.time())
	end
	return true
end
clock:interval(20 * 1000)
clock:register()
