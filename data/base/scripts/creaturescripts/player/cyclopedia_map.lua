-- Cyclopedia Map: exploration data at login and, every think, the current area and the points of interest reached
-- (0xDD, see data/libs/systems/cyclopedia_map.lua).
if not CyclopediaMap then
	dofile(CORE_DIRECTORY .. "/libs/systems/cyclopedia_map.lua")
end

local cyclopediaMapLogin = CreatureEvent("CyclopediaMapLogin")

function cyclopediaMapLogin.onLogin(player)
	if not CyclopediaMap.isSupported(player) then
		return true
	end
	player:registerEvent("CyclopediaMapThink")
	player:registerEvent("CyclopediaMapLogout")
	CyclopediaMap.onLogin(player)
	return true
end

cyclopediaMapLogin:register()

local cyclopediaMapThink = CreatureEvent("CyclopediaMapThink")

function cyclopediaMapThink.onThink(creature, interval)
	local player = creature:getPlayer()
	if player then
		CyclopediaMap.onPlayerThink(player)
	end
	return true
end

cyclopediaMapThink:register()

local cyclopediaMapLogout = CreatureEvent("CyclopediaMapLogout")

function cyclopediaMapLogout.onLogout(player)
	CyclopediaMap.onLogout(player)
	return true
end

cyclopediaMapLogout:register()
