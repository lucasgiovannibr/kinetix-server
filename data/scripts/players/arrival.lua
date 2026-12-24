-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What a player hears and gets on entering the world.
-- What is lost without premium, by what it was before, and the way back.
local promoted = { [1] = 5, [2] = 6, [3] = 7, [4] = 8, [9] = 10 }
local common = {}
for before, after in pairs(promoted) do
	common[after] = before
end

on.login(function(player)
	local last = player:last_login()
	if last == 0 then
		player:message("Please choose your outfit.", "login")
		player:open_wardrobe()
	else
		player:message(("Your last visit in %s: %s."):format(world.name(), date("%d %b %Y %X", last)), "login")
	end

	-- The promotion is bought once and works while there is premium.
	local vocation = player:vocation()
	if not player:is_premium() then
		if common[vocation] then
			player:set_data("promoted", true)
			player:set_vocation(common[vocation])
		end
	elseif promoted[vocation] and player:data("promoted") then
		player:set_vocation(promoted[vocation])
	end

	local creature, boss = world.boosted()
	if creature then
		player:message(("Today's boosted creature: %s."):format(creature), "news")
	end
	if boss then
		player:message(("Today's boosted boss: %s."):format(boss), "news")
	end

	local rewards = player:rewards()
	if rewards > 0 then
		player:message(("You have %d reward%s in your reward chest."):format(rewards, rewards > 1 and "s" or ""), "login")
	end
end)
