-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What the taints of the soul war do in a fight. Only players who have one
-- are asked about, so the fights of all others never come here.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old = classes.old

local taints = {}
local tainted = {} -- by number of the player

local function mark(player, has)
	local number = native.creature(player, "number")
	if number then
		tainted[number] = has or nil
		native.heed(player, "strikes", has)
		if has then
			native.heed(player, "hurt", true)
		end
	end
end

function taints.after_library()
	local show, clear = Player.setTaintIcon, Player.resetTaintConditions
	if not show or not clear then
		return
	end
	function Player:setTaintIcon(level)
		local shown = show(self, level) -- which clears it first
		mark(self, true)
		return shown
	end
	function Player:resetTaintConditions()
		mark(self, false)
		return clear(self)
	end
	classes.own(Player.setTaintIcon)
	classes.own(Player.resetTaintConditions)
end

-- A blow of a monster may be harder; conditions are asked about elsewhere.
function taints.hurt(who, by, one, first, two, second, origin)
	local wounded = tainted[native.creature(who, "number") or 0]
	if not wounded or not by or origin == ORIGIN_CONDITION or not native.monster_key(by) then
		return first, second
	end
	local damage = { origin = origin, primary = { value = first, type = one }, secondary = { value = second, type = two } }
	parts.callbacks("creatureOnCombat", old(by), old(who), damage)
	return damage.primary.value, damage.secondary.value
end

function kinetix.hooks.struck(who, by)
	local damage = { origin = ORIGIN_SPELL, primary = { value = 0 }, secondary = { value = 0 } }
	parts.callbacks("creatureOnCombat", old(by), old(who), damage)
end

kinetix.listen("logout", function(player)
	tainted[native.creature(player, "number") or 0] = nil
	return true
end, function() end)

return taints
