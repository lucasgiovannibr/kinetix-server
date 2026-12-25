-- Elite option and Elite Bounty Points shop of the Task Board (OTClient only).
local OPCODE_TASKBOARD_ELITE = 227
local COOLDOWN = 300 -- ms

local lastRequest = {}

local taskboardElite = CreatureEvent("TaskboardElite")

function taskboardElite.onExtendedOpcode(player, opcode, buffer)
	if opcode ~= OPCODE_TASKBOARD_ELITE then
		return true
	end
	local now = systemTime()
	local playerId = player:getId()
	if now - (lastRequest[playerId] or 0) < COOLDOWN then
		return true
	end
	lastRequest[playerId] = now

	local taskboard = rawget(_G, "Taskboard")
	if taskboard and taskboard.handleElite then
		taskboard.handleElite(player, buffer)
	end
	return true
end

taskboardElite:register()
