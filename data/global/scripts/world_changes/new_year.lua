-- New Year. NewYearActive comes from the script of the event (data/json/eventscheduler/scripts).
-- From the wiki: Ned Nobel sells fireworks rockets northeast of the entrance of Ab'Dendriel.
local position = Position(32652, 31700, 7)

local startup = GlobalEvent("NewYearStartup")
function startup.onStartup()
	if NewYearActive then
		local npc = Game.createNpc("Ned Nobel", position)
		if npc then
			npc:setMasterPos(npc:getPosition())
		else
			logger.warn("[NewYear] could not create Ned Nobel at {}", position)
		end
	end
	return true
end
startup:register()
