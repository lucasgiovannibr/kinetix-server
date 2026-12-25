-- Improved Respawn Rate of the Cyclopedia Map: the areas change once per server save
-- (rules in data/libs/systems/cyclopedia_map.lua).
if not CyclopediaMap then
	dofile(CORE_DIRECTORY .. "/libs/systems/cyclopedia_map.lua")
end

local startup = GlobalEvent("ImprovedRespawnStartup")

function startup.onStartup()
	CyclopediaMap.updateImprovedAreas()
	CyclopediaMap.applyImprovedAreas()
	return true
end

startup:register()

-- for a server that stays open through the server save
local daily = GlobalEvent("ImprovedRespawnDaily")

function daily.onThink(interval, lastExecution)
	if CyclopediaMap.updateImprovedAreas() then
		CyclopediaMap.applyImprovedAreas()
		for _, player in ipairs(Game.getPlayers()) do
			CyclopediaMap.sendDonationList(player)
		end
	end
	return true
end

daily:interval(60 * 1000)
daily:register()
