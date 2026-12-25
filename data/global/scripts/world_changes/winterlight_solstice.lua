-- The island of the Percht Queen is always on the map; only the boat in Svargrond depends on the event.
-- WinterlightSolsticeActive comes from the script of the event (data/json/eventscheduler/scripts).
local config = {
	svargrondBoat = 35744, -- action id of the bones in the boat, north of the ship of Svargrond
	islandBoat = 35745,
	island = Position(33776, 31111, 7),
	svargrond = Position(32326, 31105, 7),
	-- The underground of the Soul War begins right to the east, so each floor has its own limit
	areas = {
		{ from = Position(33740, 30990, 5), to = Position(33905, 31135, 7) },
		{ from = Position(33740, 30990, 8), to = Position(33880, 31135, 8) },
		{ from = Position(33740, 30990, 9), to = Position(33865, 31135, 9) },
	},
	-- The map sends these two portals to the open sea; they link the island and the lair of the queen.
	-- The way in has no destination: its script only lets perchts pass.
	portals = {
		{ position = Position(33790, 31106, 9), destination = Position(33808, 31090, 9) },
		{ position = Position(33807, 31090, 9), destination = Position(0, 0, 0) },
	},
}

local function travel(player, destination)
	player:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
	player:teleportTo(destination)
	destination:sendMagicEffect(CONST_ME_TELEPORT)
end

local function isOnIsland(position)
	for _, area in ipairs(config.areas) do
		if position:isInRange(area.from, area.to) then
			return true
		end
	end
	return false
end

local boat = Action()

function boat.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if item.actionid == config.islandBoat then
		travel(player, config.svargrond)
		return true
	end

	if not WinterlightSolsticeActive then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "This boat only sails during the Winterlight Solstice.")
		return true
	end

	travel(player, config.island)
	return true
end

boat:aid(config.svargrondBoat, config.islandBoat)
boat:register()

-- Who logged out on the island comes back to Svargrond after the event
local islandLogin = CreatureEvent("WinterlightSolsticeLogin")

function islandLogin.onLogin(player)
	if not WinterlightSolsticeActive and not player:getGroup():getAccess() and isOnIsland(player:getPosition()) then
		travel(player, config.svargrond)
	end
	return true
end

islandLogin:register()

local islandPortals = GlobalEvent("WinterlightSolsticePortals")

function islandPortals.onStartup()
	for _, portal in ipairs(config.portals) do
		local tile = Tile(portal.position)
		local item = tile and tile:getItemById(1949)
		if item then
			item:setDestination(portal.destination)
		end
	end
	if WinterlightSolsticeActive then
		logger.info("[Winterlight Solstice] The boat in Svargrond sails to the island")
	end
	return true
end

islandPortals:register()
