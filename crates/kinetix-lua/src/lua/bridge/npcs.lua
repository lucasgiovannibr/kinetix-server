-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- NPCs, with the names of Canary. The engine keeps who talks to whom, moves
-- them and does the trading; scripts say what they answer.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old = classes.old

local kinds = {} -- by name
local npcs = { kinds = kinds }

---------------------------------------------------------------------- kinds

local _, type_meta = classes.make("NpcType", nil, function(name)
	return type(name) == "string" and kinds[name:lower()] or nil
end)
type_meta.has_objects = true

function type_meta.__eq(one, other)
	return rawequal(one, other)
end

function Game.createNpcType(name)
	return setmetatable({ key = name }, type_meta)
end

function NpcType:getName()
	return self.shown or self.key
end

local calls = { onThink = true, onSay = true, onCloseChannel = true, onBuyItem = true, onSellItem = true }
-- The engine does what these are for: it knows where everyone is, and what
-- NPCs say of an item is the same as looking at it.
local unneeded = { onAppear = true, onDisappear = true, onMove = true, onCheckItem = true }

local function assign(self, key, value)
	if calls[key] then
		self.calls = self.calls or {}
		self.calls[key] = { run = value, number = kinetix.keep(value) }
	elseif not unneeded[key] then
		rawset(self, key, value)
	end
end

local function register(self, mask)
	local name = self.key
	self.mask, self.shown = mask, mask.name
	if not kinds[name:lower()] then
		kinds[name:lower()] = self
	end
	if NpcDialogProfessionByName and mask.flags and type(mask.flags.profession) == "string" then
		NpcDialogProfessionByName[self:getName():lower()] = mask.flags.profession:lower()
	end
	return true
end

-- The library of Canary has its own; this one is put in its place.
function npcs.take_over()
	type_meta.__newindex = assign
	NpcType.register = register
	classes.own(register)
	parts.money.take_over()
end

-- The engine tells clients who they talk to, so the windows of the library
-- have nothing to do.
function npcs.keep_library()
	if not NpcDialog then
		return
	end
	local function nothing() end
	classes.own(nothing)
	for _, name in ipairs({ "add", "remove", "clear", "sendWindow", "closeLostInteractions" }) do
		NpcDialog[name] = nothing
	end
end

-- Gives the kinds to the engine, once it is known which scripts can run.
function npcs.finish()
	for name, kind in pairs(kinds) do
		local think = kind.calls and kind.calls.onThink
		kind.mask.thinks = think ~= nil and kinetix.can_run(think.number)
		local ok, notes = pcall(native.define_npc, name, kind.mask)
		if ok then
			for _, note in ipairs(notes) do
				native.log("debug", name .. ": " .. note)
			end
		else
			native.log("warn", ("the NPC %s could not be read: %s"):format(name, tostring(notes)))
		end
		-- The engine has all of it now.
		kind.mask = nil
	end
end

local function kind_of(npc)
	local name = native.npc_key(npc)
	return name and kinds[name]
end

-- Runs what a kind answers to something. False when nothing does.
local function call(npc, what, ...)
	local kind = kind_of(npc)
	local known = kind and kind.calls and kind.calls[what]
	if not known or not kinetix.can_run(known.number) then
		return false
	end
	known.run(old(npc), ...)
	return true
end

function npcs.think(who, interval)
	return call(who, "onThink", interval)
end

function kinetix.hooks.heard(npc, by, text, privately)
	if native.monster_key(npc) then
		return parts.monsters.hear(npc, by, text)
	end
	parts.money.with_names(by, function()
		call(npc, "onSay", old(by), privately and TALKTYPE_PRIVATE_PN or TALKTYPE_SAY, text)
	end)
end

function kinetix.hooks.parted(npc, by)
	local player = old(by)
	if player then
		call(npc, "onCloseChannel", player)
	end
end

local function plural(count, name)
	return count == 1 and name or name .. "s"
end

-- Takes the money, gives the goods and tells the player.
local function deliver(npc, player, kind, amount, count, ignores_weight, in_bags)
	local got, bags, price, bags_price, reason =
		native.deliver(player, kind, amount, count, ignores_weight, in_bags)
	if not got then
		player:sendCancelMessage(reason)
		return false
	end
	local name, currency = native.type(kind, "name"), npc:getCurrency()
	local text
	if currency == ITEM_GOLD_COIN then
		local total = price + bags_price
		text = bags > 0 and (" and %d %s"):format(bags, plural(bags, "shopping bag")) or ""
		text = ("Bought %dx %s%s for %d %s."):format(got, name, text, total, plural(total, "gold coin"))
	else
		text = ("Bought %dx %s for %d %s"):format(got, name, price, plural(price, native.type(currency, "name")))
		if bags > 0 then
			text = text .. (" and %dx %s for %d %s"):format(bags, plural(bags, "shopping bag"), bags_price, plural(bags_price, "gold coin"))
		end
		text = text .. "."
	end
	player:sendTextMessage(MESSAGE_TRADE, text)
	return true
end

function kinetix.hooks.buying(npc, who, kind, amount, count, ignores_weight, in_bags, price)
	local player = old(who)
	if player and not call(npc, "onBuyItem", player, kind, amount, count, ignores_weight, in_bags, price) then
		deliver(old(npc), player, kind, amount, count, ignores_weight, in_bags)
	end
end

function kinetix.hooks.sold(npc, who, kind, amount, count, keeps_worn, price)
	local player = old(who)
	if player then
		call(npc, "onSellItem", player, kind, amount, count, keeps_worn, native.type(kind, "name"), price)
	end
end

----------------------------------------------------------------------- npcs

function npcs.named(name)
	name = name:lower()
	for _, npc in ipairs(native.npcs()) do
		if native.npc_key(npc) == name then
			return old(npc)
		end
	end
end

function Npc:isNpc()
	return true
end

function Npc:getCurrency()
	return native.npc_kind(native.npc_key(self), "currency")
end

function Npc:getSpeechBubble()
	return native.npc_kind(native.npc_key(self), "bubble")
end

function Npc:isMerchant()
	return (native.npc_kind(native.npc_key(self), "goods") or 0) > 0
end

function Npc:setMasterPos(position)
	native.set_home(self, classes.xyz(position))
	return true
end

-- Private words need who they are for; the others are for all around.
function Npc:say(text, kind, _, target)
	kind = kind or TALKTYPE_PRIVATE_NP
	if kind == TALKTYPE_PRIVATE_NP then
		local player = Player(target)
		if not player then
			return false
		end
		native.npc_answer(self, player, tostring(text))
	elseif kind == TALKTYPE_SAY or kind == TALKTYPE_YELL then
		native.npc_say(self, tostring(text), kind == TALKTYPE_YELL)
	else
		return native.say(self, tostring(text), nil, target)
	end
	return true
end

function Npc:turnToCreature(creature)
	native.face(self, creature)
	return true
end

function Npc:setPlayerInteraction(player, topic)
	return native.begin_talk(self, player, topic or 0)
end

function Npc:removePlayerInteraction(player)
	native.end_talk(self, player)
	return true
end

function Npc:isInteractingWithPlayer(player)
	return native.topic(self, player) ~= nil
end

function Npc:isPlayerInteractingOnTopic(player, topic)
	return native.topic(self, player) == (topic or 0)
end

function Npc:isInTalkRange(position, range)
	local here = self:getPosition()
	return here ~= nil and here.z == position.z
		and math.max(math.abs(here.x - position.x), math.abs(here.y - position.y)) <= (range or 4)
end

function Npc:getDistanceTo(creature)
	local here, there = self:getPosition(), Creature(creature)
	there = there and there:getPosition()
	if not here or not there or here.z ~= there.z then
		return -1
	end
	return math.max(math.abs(here.x - there.x), math.abs(here.y - there.y))
end

function Npc:openShopWindow(player)
	return (native.open_shop(self, player))
end

function Npc:openShopWindowTable(player, items)
	local opened, notes = native.open_shop(self, player, items)
	for _, note in ipairs(notes) do
		native.log("debug", self:getName() .. ": " .. note)
	end
	return opened
end

function Npc:closeShopWindow(player)
	native.close_shop(player)
	return true
end

function Npc:sellItem(player, kind, count, amount, _, ignores_weight, in_bags)
	return deliver(self, player, kind, amount or 1, count, ignores_weight == true, in_bags == true)
end

function Npc:move(direction)
	return native.step(self, direction)
end

function Npc:place(position)
	return self:teleportTo(position, true) and self or nil
end

function Player:addMapMark(position, icon, text)
	local x, y, z = classes.xyz(position)
	native.mark_map(self, x, y, z, icon, tostring(text or ""))
	return true
end

function Game.createNpc(name, position)
	local x, y, z = classes.xyz(position)
	return old(native.create_npc(tostring(name), x, y, z))
end

function Game.getNpcCount()
	return #native.npcs()
end

return npcs
