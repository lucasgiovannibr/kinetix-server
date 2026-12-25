-- Anniversary Calendar: the 2 hours of a temporary bonus only run while the character has the battle sign
local anniversaryBuff = GlobalEvent("anniversaryCalendar.buff.onThink")

function anniversaryBuff.onThink(interval, lastExecution)
	local calendar = rawget(_G, "AnniversaryCalendar")
	if calendar and calendar.tick then
		calendar.tick(calendar.config.buffTick)
	end
	return true
end

anniversaryBuff:interval(5000)
anniversaryBuff:register()
