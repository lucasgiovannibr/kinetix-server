-- Make Believe Quest: the way to the boss rooms. In the game the portals to the three bosses are in the room of Wayland Smythers,
-- in the Radiant Ascendancy, which this map does not have: here a portal beside him, in the temple of Thais, leads to a hall with them.
-- Between Maior Domus and Phosphorus there is the room of the Elite Fanatics (elite_fanatics.lua). ASSUMED(15.30): it is only for the
-- first time, and after that the portal goes straight to Phosphorus.
-- As in the quest, Mimar Haffar opens the way to Maior Domus, and Maior Domus the way to Phosphorus (a win in learning mode does
-- not count). ASSUMED(15.30): the text for who may not pass yet.
local PORTAL_ID = 34111
local TEMPLE = Position(32373, 32240, 7)
local TEMPLE_ARRIVAL = Position(32372, 32241, 7)
local HALL_ARRIVAL = Position(34328, 32327, 4)

local portals = {
	{ from = TEMPLE, to = HALL_ARRIVAL },
	{ from = Position(34328, 32331, 4), to = TEMPLE_ARRIVAL },
	{ from = Position(34323, 32323, 4), to = Position(34328, 32363, 10) },
	{ from = Position(34328, 32323, 4), to = Position(34330, 32393, 4), needs = "Mimar Haffar" },
	{ from = Position(34333, 32323, 4), to = Position(34330, 32423, 4), needs = "Maior Domus", first = Position(34328, 32456, 4) },
}

local function mayPass(player, bossName)
	if not bossName or player:getGroup():getAccess() then
		return true
	end
	return BossDifficulty.getCleared(player, MonsterType(bossName):raceId()) > 0
end

for _, portal in ipairs(portals) do
	local step = MoveEvent()
	function step.onStepIn(creature, item, position, fromPosition)
		local player = creature:getPlayer()
		if not player then
			return true
		end
		if mayPass(player, portal.needs) then
			local destination = portal.first and not EliteFanatics.hasPassed(player) and portal.first or portal.to
			player:teleportTo(destination)
			destination:sendMagicEffect(CONST_ME_TELEPORT)
			return true
		end
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have to defeat " .. portal.needs .. " first.")
		player:teleportTo(HALL_ARRIVAL, true)
		return true
	end
	step:type("stepin")
	step:position(portal.from)
	step:register()
end

local templePortal = GlobalEvent("MakeBelieveTemplePortal")
function templePortal.onStartup()
	local tile = Tile(TEMPLE)
	if tile and not tile:getItemById(PORTAL_ID) then
		Game.createItem(PORTAL_ID, 1, TEMPLE)
	end
	return true
end
templePortal:register()
