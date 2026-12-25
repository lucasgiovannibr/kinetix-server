-- Desmond Cheers stands in the depot of Thais only while the Anniversary Calendar runs (December 1 to January 15)
-- ASSUMED(15.40): the exact tile; the news only says "Thais' depot"
local NPC_NAME = "Desmond Cheers"
local NPC_POSITION = Position(32347, 32222, 6)

local npcId

local function update()
	local calendar = rawget(_G, "AnniversaryCalendar")
	local running = calendar ~= nil and calendar.isRunning()
	local npc = npcId and Npc(npcId)
	if running and not npc then
		npc = Game.createNpc(NPC_NAME, NPC_POSITION)
		if not npc then
			logger.error("[AnniversaryCalendar] Could not create the NPC {}", NPC_NAME)
			return
		end
		npcId = npc:getId()
		npc:setMasterPos(NPC_POSITION)
	elseif npc and not running then
		npc:remove()
		npcId = nil
	end
end

local startup = GlobalEvent("AnniversaryCalendarNpcStartup")

function startup.onStartup()
	update()
	return true
end

startup:register()

local check = GlobalEvent("AnniversaryCalendarNpcCheck")

function check.onThink()
	update()
	return true
end

check:interval(60000)
check:register()
