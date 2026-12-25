-- Sends the Anniversary Calendar to OTClient 15.40 at login and opens it at every login while there is a reward
-- to claim; once everything available is claimed it stays closed until the next day unlocks
local callback = EventCallback("AnniversaryCalendarPlayerOnLoginComplete")

function callback.playerOnLoginComplete(player)
	local calendar = rawget(_G, "AnniversaryCalendar")
	if not calendar then
		return
	end
	-- the client opens the window at every calendar packet
	if calendar.hasClaimable(player) then
		calendar.send(player)
	end
end

callback:register()
