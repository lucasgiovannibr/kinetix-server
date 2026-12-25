-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Bosses whose fight has a difficulty. The rules and the window are in the
-- library of Canary; here is what they need from the engine.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old, all = classes.old, classes.all

local bosses = {}

function Monster:setDropLoot(leaves)
	native.set_barren(self, not leaves)
	return true
end

-- Whether defeating it counts for the bosstiary.
function Monster:setBosstiaryProgress(counts)
	native.set_counted(self, counts ~= false)
	return true
end

-- The difficulty a boss died on. One that scripts of the staff brought has
-- none, and leaves what it does on the first.
local function level_of(rules, monster)
	local level = rules.levelOfMonster(monster:getId())
	return level or rules.bossInfo[monster:getName():lower()] and 1
end

local function share(rules, who)
	local monster = old(who)
	local kind = monster:getType()
	local level = kind:isRewardBoss() and level_of(rules, monster)
	if not level or level == 0 then
		return
	end
	local fighters, race = all(native.fighters(who)), kind:raceId()
	local items, odds = {}, {}
	for index, player in ipairs(fighters) do
		items[index], odds[index] = {}, {}
		for item, times in pairs(rules.lootItemFactors(player, race, monster:getName(), level) or {}) do
			table.insert(items[index], item)
			table.insert(odds[index], times)
		end
	end
	local found = native.share_spoils(who, rules.lootFactor(level), fighters, items, odds)
	for index, player in ipairs(fighters) do
		local loot = {}
		for _, item in ipairs(found[index]) do
			loot[item] = { count = 1 }
		end
		-- Bad luck counts until one of the best pieces comes.
		rules.applyPityResult(player, race, rules.lootHasPityItem(race, loot))
	end
end

-- What a boss leaves follows the difficulty of its fight. If this goes wrong,
-- the engine shares what it usually does.
function bosses.fell(who)
	local rules = rawget(_G, "BossDifficulty")
	if not rules or not rules.lootItemFactors or not native.monster_key(who) then
		return
	end
	local ok, reason = pcall(share, rules, who)
	if not ok then
		native.log("error", "could not share what a boss left: " .. tostring(reason))
	end
end

-- The window of Canary asks its own client to show who has to wait, and does
-- nothing when the fight is started anyway. The official client is not told,
-- so the lever itself answers, with the reason.
function bosses.after_library()
	local rules = rawget(_G, "BossDifficulty")
	if not rules or not rules.openWindow then
		return
	end
	local open = rules.openWindow
	function rules.openWindow(...)
		local window = open(...)
		window.cooldownMask = 0
		return window
	end
	classes.own(rules.openWindow)
end

return bosses
