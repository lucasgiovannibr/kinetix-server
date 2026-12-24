-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Outfits, mounts, familiars and blessings, with the names of Canary.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

local lists = {}
local function look_named(kind, value, fits)
	lists[kind] = lists[kind] or native.looks(kind)
	for _, look in ipairs(lists[kind]) do
		local same = look.number == value or type(value) == "string" and look.name:lower() == value:lower()
		if same and (not fits or look.fits == fits) then
			return look
		end
	end
end

-- A name tells the outfit of the sex of the player; a number is a look.
local function outfit_of(player, value)
	if type(value) == "number" then
		return value
	end
	local look = look_named("outfits", tostring(value), player:getSex())
	if not look then
		error("there is no outfit '" .. tostring(value) .. "'", 3)
	end
	return look.look
end

function Player:addOutfit(outfit, addons)
	return native.give_outfit(self, outfit_of(self, outfit), addons or 0)
end

function Player:addOutfitAddon(outfit, addons)
	return native.give_outfit(self, outfit_of(self, outfit), addons)
end

function Player:hasOutfit(outfit, addons)
	return native.has_outfit(self, outfit_of(self, outfit), addons or 0)
end

function Player:removeOutfit(outfit)
	return native.take_outfit(self, outfit_of(self, outfit), nil)
end

function Player:removeOutfitAddon(outfit, addons)
	return native.take_outfit(self, outfit_of(self, outfit), addons)
end

function Player:addMount(mount)
	local look = look_named("mounts", mount)
	return look and native.give_mount(self, look.number)
end

function Player:hasMount(mount)
	local look = look_named("mounts", mount)
	return look and native.has_mount(self, look.number)
end

function Player:removeMount(mount)
	local look = look_named("mounts", mount)
	return look and native.take_mount(self, look.number)
end

function Player:addFamiliar(look)
	return native.give_familiar(self, look)
end

function Player:openImbuementWindow()
	native.open_imbuing(self)
	return true
end

function Player:closeImbuementWindow()
	native.close_imbuing(self)
	return true
end

function Player:applyImbuementScroll(item, scroll)
	local reason = native.use_imbuing_scroll(self, item, scroll)
	if reason then
		native.tell(self, "failure", reason)
	end
	return not reason
end

function Player:clearAllImbuements(item)
	return native.clear_imbuements(self, item)
end

function Player:sendOutfitWindow()
	native.open_wardrobe(self)
	return true
end

function Player:removeFamiliar(look)
	return native.take_familiar(self, look)
end

function Player:hasFamiliar(look)
	return native.has_familiar(self, look)
end

function Player:getFamiliarLooktype()
	return native.creature(self, "familiar")
end

function Player:setFamiliarLooktype(look)
	native.choose_familiar(self, look)
	return true
end

local mount_meta
Mount, mount_meta = classes.make("Mount", nil, function(value)
	local look = look_named("mounts", value)
	return look and setmetatable({ look = look }, mount_meta)
end)
mount_meta.has_objects = true

function Mount:getId() return self.look.number end
function Mount:getName() return self.look.name end
function Mount:getClientId() return self.look.look end
function Mount:getSpeed() return self.look.speed end

------------------------------------------------------------------ blessings

function Player:getBlessingCount(blessing, _)
	return (native.creature(self, "blessings") or {})[blessing == 0 and 1 or blessing] or 0
end

function Player:hasBlessing(blessing)
	return self:getBlessingCount(blessing) > 0
end

function Player:addBlessing(blessing, count)
	local many = math.min(255, self:getBlessingCount(blessing) + (count or 1))
	return native.set_blessing(self, blessing, many)
end

function Player:removeBlessing(blessing, count)
	local many = self:getBlessingCount(blessing)
	return many > 0 and native.set_blessing(self, blessing, math.max(0, many - (count or 1)))
end

function Player:getLastLoginSaved()
	return native.creature(self, "last_login")
end

function Player:getLastLogout()
	return native.creature(self, "last_logout")
end
