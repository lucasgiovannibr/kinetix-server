-- Sorting of a container asked by OTClient (extended opcode).
-- Request: "containerId:order:descending:containersFirst:nested", the last three 0 or 1.
-- Answer: "ok", "denied" or "wait".
local OPCODE_CONTAINER_SORT = 224
local COOLDOWN = 500 -- ms

local lastSort = {}

local containerSort = CreatureEvent("ContainerSort")

function containerSort.onExtendedOpcode(player, opcode, buffer)
	if opcode ~= OPCODE_CONTAINER_SORT then
		return true
	end

	local id, order, descending, containersFirst, nested = buffer:match("^(%d+):(%a+):([01]):([01]):([01])$")
	if not id or tonumber(id) > 15 then
		return true
	end

	local now = systemTime()
	local playerId = player:getId()
	if now - (lastSort[playerId] or 0) < COOLDOWN then
		player:sendExtendedOpcode(OPCODE_CONTAINER_SORT, "wait")
		return true
	end
	lastSort[playerId] = now

	-- only a container the player has open
	local container = player:getContainerById(tonumber(id))
	local sorted = container and container:sortItems(player, order, descending == "1", containersFirst == "1", nested == "1")
	player:sendExtendedOpcode(OPCODE_CONTAINER_SORT, sorted and "ok" or "denied")
	return true
end

containerSort:register()
