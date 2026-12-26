local zone = Zone("thais.rats")
zone:addArea(Position(32331, 32182, 7), Position(32426, 32261, 7))

local raid = Raid("thais.rats", {
	zone = zone,
	allowedDays = { "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday" },
	minActivePlayers = 0,
	targetChancePerDay = 30,
	maxChancePerCheck = 50,
	minGapBetween = "36h",
})

local function wave(each, untilNext)
	raid
		:addSpawnMonsters({
			{ name = "Rat", amount = each },
			{ name = "Cave Rat", amount = each },
		})
		:autoAdvance(untilNext)
end

-- Warnings at 0:00 and 30:00. Rats at 0:15, 0:25, 1:30 and 30:00, and the most at 32:00 without a warning (TibiaWiki).
-- They appear three seconds after their stage begins.
-- ASSUMED(15.40): how many in each wave. TibiaWiki speaks of around 400; fewer on purpose, for the city.
raid:addBroadcast("Rat Plague in Thais!"):autoAdvance("12s")
wave(10, "10s")
wave(10, "65s")
wave(10, "1713s")
raid:addBroadcast("Rat Plague in Thais!"):autoAdvance()
wave(10, "2m")
wave(20, "10m")

raid:register()
