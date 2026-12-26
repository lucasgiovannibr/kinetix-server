-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Players, items and item types, with the names of Canary.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old, all, type_of, code = classes.old, classes.all, classes.type_of, classes.code

local function made(name, parent, create)
	local methods, meta = classes.make(name, parent, create)
	meta.has_objects = true
	return methods, meta
end

local function position_of(ask, value)
	local x, y, z = ask(value)
	return x and Position(x, y, z)
end

------------------------------------------------------------------- creatures

local function find_creature(value)
	local kind = type(value)
	if kind == "number" then
		return old(native.numbered(value) or native.player(value))
	elseif kind == "string" then
		return old(native.player_named(value))
	elseif kind == "userdata" and classes.is_creature(value) then
		return old(value)
	end
end

local function of_class(class)
	return function(value)
		local found = find_creature(value)
		return found and native.class_of(found) == class and found or nil
	end
end

local Creature = made("Creature", nil, find_creature)

local facts = {
	getName = "name", getHealth = "health", getMaxHealth = "max_health",
	getDirection = "direction", getSpeed = "speed", getId = "number",
}
for name, fact in pairs(facts) do
	Creature[name] = function(self)
		return native.creature(self, fact)
	end
end

function Creature:isCreature()
	return true
end

function Creature:isRemoved()
	return native.creature(self, "name") == nil
end

function Creature:getPosition()
	return position_of(native.creature_position, self)
end

function Creature:getTile()
	local position = self:getPosition()
	return position and Tile(position)
end

Creature.getParent = Creature.getTile

function Creature:setDirection(direction)
	return native.turn(self, direction)
end

function Creature:teleportTo(position, pushed)
	local x, y, z = classes.xyz(position)
	local from = self:getPosition()
	if not native.teleport(self, x, y, z) then
		return false
	end
	if from and not pushed then
		if from.x == x then
			native.turn(self, from.y < y and DIRECTION_SOUTH or DIRECTION_NORTH)
		else
			native.turn(self, from.x > x and DIRECTION_WEST or DIRECTION_EAST)
		end
	end
	return true
end

-- To the tile beside it, or straight to any other.
function Creature:move(where)
	local done
	if type(where) == "number" then
		done = native.step(self, where)
	else
		done = self:teleportTo(where:getPosition(), true)
	end
	return done and RETURNVALUE_NOERROR or RETURNVALUE_NOTPOSSIBLE
end

local manners = {
	[TALKTYPE_MONSTER_SAY] = "scene", [TALKTYPE_MONSTER_YELL] = "roar",
	[TALKTYPE_SAY] = "say", [TALKTYPE_YELL] = "yell",
	[MESSAGE_POTION] = "drink",
}

function Creature:say(text, kind, _, target, position)
	local manner = manners[kind or TALKTYPE_MONSTER_SAY]
	if not manner then
		error("Creature.say of kind " .. tostring(kind) .. " does not exist in Kinetix yet", 2)
	end
	-- Some give a zero where there is no one in particular.
	target = type(target) == "table" and target or nil
	return native.say(self, tostring(text), manner, position, target)
end

made("Monster", "Creature", of_class(6))
made("Npc", "Creature", function(value)
	if type(value) == "string" then
		return parts.npcs.named(value)
	end
	return of_class(7)(value)
end)

local Player = made("Player", "Creature", of_class(2))

facts = {
	getGuid = "character", getAccountId = "account", getAccountType = "rank",
	getLevel = "level", getExperience = "experience",
	getMana = "mana", getMaxMana = "max_mana", getSoul = "soul", getStamina = "stamina",
	getCapacity = "capacity", getFreeCapacity = "free_capacity",
}
for name, fact in pairs(facts) do
	Player[name] = function(self)
		return native.creature(self, fact)
	end
end

function Player:isPlayer()
	return true
end

-- What equipment and conditions add is not told apart yet.
Player.getBaseMaxHealth = Creature.getMaxHealth
Player.getBaseMaxMana = Player.getMaxMana

function Player:getVocation()
	local vocation = native.creature(self, "vocation")
	return vocation and Vocation(vocation)
end

function Player:getGroup()
	local rank = native.creature(self, "rank")
	return rank and Group(rank)
end

function Player:hasGroupFlag(flag)
	return self:getGroup():hasFlag(flag)
end

-- There is no way to choose one yet, so no one has.
function Player:getPronoun()
	return PLAYERPRONOUN_UNSET
end

function Player:getPremiumDays()
	local left = native.creature(self, "premium_until") - os.time()
	return math.max(0, math.ceil(left / 86400))
end

-- Messages that are only text, by their class.
local kinds = {
	[MESSAGE_LOGIN] = "login",
	[MESSAGE_ADMINISTRATOR] = "administrator",
	[MESSAGE_EVENT_ADVANCE] = "event",
	[MESSAGE_GAME_HIGHLIGHT] = "highlight",
	[MESSAGE_FAILURE] = "failure",
	[MESSAGE_LOOK] = "look",
	[MESSAGE_STATUS] = "status",
	[MESSAGE_LOOT] = "loot",
	[MESSAGE_TRADE] = "trade",
	[MESSAGE_GUILD] = "guild",
	[MESSAGE_PARTY] = "party",
	[MESSAGE_PARTY_MANAGEMENT] = "party_news",
	[MESSAGE_REPORT] = "report",
	[MESSAGE_HOTKEY_PRESSED] = "hotkey",
	[MESSAGE_ATTENTION] = "attention",
	[MESSAGE_BEYOND_LAST] = "achievement",
	[MESSAGE_BOOSTED_CREATURE] = "news",
	[MESSAGE_OFFLINE_TRAINING] = "training",
	-- Those of what someone got back or learned go with a place and an amount,
	-- which scripts seldom give. The text alone goes where the others go.
	[MESSAGE_HEALED] = "status",
	[MESSAGE_EXPERIENCE] = "status",
	[MESSAGE_EXPERIENCE_OTHERS] = "status",
}

function Player:sendTextMessage(kind, text)
	if not kinds[kind] then
		error("Player.sendTextMessage of kind " .. tostring(kind) .. " does not exist in Kinetix yet", 2)
	end
	return (native.tell(self, kinds[kind], tostring(text)))
end

-- Gone from the game as storages: a value of -1 is the same as none.
function Player:getStorageValue(key)
	if type(key) ~= "number" then
		-- A name that does not exist; it was never set.
		native.log("debug", "a storage was read by " .. type(key))
		return -1
	end
	return native.data(self, ("storage.%d"):format(key)) or -1
end

function Player:setStorageValue(key, value)
	if key == nil then
		error("the storage has no key", 2)
	end
	value = math.floor(tonumber(value) or 0)
	local before = self:getStorageValue(key)
	local done = native.set_data(self, ("storage.%d"):format(key), value ~= -1 and value or nil)
	if done and value ~= before then
		parts.records.note(self, key, value)
		parts.callbacks("playerOnStorageUpdate", self, key, value, before, native.now())
	end
	return done
end

function Player:kv()
	return parts.store(self, "")
end

function Player:getSlotItem(slot)
	return slot >= 0 and slot <= 255 and old(native.worn(self, slot)) or nil
end

function Player:getStoreInbox()
	return self:getSlotItem(CONST_SLOT_STORE_INBOX) or false
end

function Player:getInbox()
	return old(native.depot(self)) or false
end

-- The box with a number, from 1. Canary also has one that is nowhere: 99.
function Player:getDepotChest(number)
	return number >= 1 and number <= 20 and old(native.depot(self, number)) or false
end

function Player:getStashCount()
	return native.stashed(self)
end

function Player:getStashItemCount(id)
	local kind = type_of(id)
	return kind and native.stashed(self, kind) or nil
end

function Player:addItemStash(id, count)
	return native.stash(self, id, count or 1)
end

function Player:removeStashItem(id, count)
	local kind = type_of(id)
	return kind and native.take_stashed(self, kind, count) or false
end

function Player:openStash(anywhere)
	return (native.open_stash(self, anywhere == true))
end

-- Whether the depot is at hand is told by the server itself.
function Player:setSpecialContainersAvailable()
	return true
end

local function amount(sub_type)
	return sub_type and sub_type ~= -1 and sub_type or nil
end

function Player:getItemCount(id, sub_type)
	local kind = type_of(id)
	return kind and native.carried(self, kind, amount(sub_type)) or 0
end

function Player:removeItem(id, count, sub_type, not_worn)
	local kind = type_of(id)
	if not kind then
		return nil
	elseif (count or 0) == 0 then
		return true
	elseif not_worn then
		-- What is worn may not count: refuse it when that could be touched.
		for slot = CONST_SLOT_FIRST, CONST_SLOT_LAST do
			local worn = self:getSlotItem(slot)
			if worn and worn:getId() == kind then
				return false
			end
		end
	end
	return (native.take(self, kind, count, amount(sub_type)))
end

local function search(items, kind, sub_type, deep)
	for _, item in ipairs(items) do
		if native.item(item, "type") == kind and (not sub_type or native.item(item, "count") == sub_type) then
			return item
		end
		local inside = deep and native.item_contents(item)
		local found = inside and search(inside, kind, sub_type, deep)
		if found then
			return found
		end
	end
end

function Player:getItemById(id, deep, sub_type)
	local kind = type_of(id)
	-- What was bought in the store counts too.
	local worn = {}
	for slot = CONST_SLOT_FIRST, CONST_SLOT_STORE_INBOX do
		worn[#worn + 1] = native.worn(self, slot)
	end
	return kind and old(search(worn, kind, amount(sub_type), deep))
end

-- How Canary splits an amount: piles of up to 100, or that many single ones.
local function piles(kind, count, sub_type)
	local list = {}
	if native.type(kind, "stackable") then
		while count > 0 do
			list[#list + 1] = math.min(count, 100)
			count = count - 100
		end
	else
		for index = 1, count do
			list[index] = sub_type
		end
	end
	return list
end
classes.piles = piles

local function has_amount(kind)
	return native.type(kind, "stackable") or native.type(kind, "fluid") or native.type(kind, "charged")
end
classes.has_amount = has_amount

local function lay(item, position)
	return native.lay_down(item, position.x, position.y, position.z)
end

-- All or nothing, unlike in Canary, which stops halfway when room ends.
function Player:addItem(id, count, may_drop, sub_type, slot, tier)
	local kind = type_of(id)
	if not kind or native.creature(self, "name") == nil then
		return nil
	end
	if slot and slot ~= CONST_SLOT_WHEREEVER and slot ~= 0 then
		error("Player.addItem to a slot does not exist in Kinetix yet", 2)
	end
	count = math.floor(count or 1)
	local list
	if native.type(kind, "stackable") then
		list = piles(kind, may_drop ~= nil and sub_type and math.max(count, 1) * sub_type or count)
	elseif has_amount(kind) and may_drop == nil then
		list = { count }
	else
		list = piles(kind, math.max(count, 1), sub_type or 1)
	end
	if #list == 0 then
		return nil
	end
	local items = {}
	local plain = not (tier and tier > 0)
	local wanted = {}
	for index, units in ipairs(list) do
		wanted[index] = { kind, native.type(kind, "stackable") and units or 1 }
		plain = plain and (units == 1 or native.type(kind, "stackable"))
	end
	local reason
	if plain then
		items, reason = native.give(self, wanted)
	elseif #list == 1 then
		local item = native.create(kind, list[1])
		if tier and tier > 0 then
			native.set_attribute(item, "tier", tier)
		end
		local ok
		ok, reason = native.hand_over(item, self)
		items = ok and { item } or nil
	else
		error("Player.addItem of several items with amounts does not exist in Kinetix yet", 2)
	end
	if not items then
		if may_drop == false then
			native.tell(self, "failure", reason)
			return nil
		end
		local here = self:getPosition()
		items = {}
		for index, units in ipairs(list) do
			local item = native.create(kind, units)
			if tier and tier > 0 then
				native.set_attribute(item, "tier", tier)
			end
			if not lay(item, here) then
				return nil
			end
			items[index] = item
		end
	end
	if #items == 1 then
		return old(items[1])
	end
	return all(items)
end

local function is_loose(item)
	local holder = native.item_parent(item)
	return holder == nil
end

-- What Canary does by itself when a script asks for a window to be drawn again:
-- here every change is already shown.
function Player:sendUpdateContainer()
	return true
end

function doPlayerAddItem(player, id, count, may_drop, sub_type)
	player = Player(player)
	if not player then
		return false
	end
	local item = player:addItem(id, count or 1, may_drop ~= false, sub_type or 1)
	if type(item) == "table" then
		item = item[1]
	end
	return item and item.uid or false
end

function Player:addItemEx(item, may_drop)
	if not is_loose(item) then
		error("the item already is somewhere", 2)
	end
	local ok, reason = native.hand_over(item, self)
	if not ok and may_drop then
		ok, reason = lay(item, self:getPosition())
	end
	return code(ok, reason)
end

----------------------------------------------------------------------- items

-- Items named by a number, as Canary's `uid`: the one the map gives, or one
-- above all of those.
local numbered = setmetatable({}, { __mode = "v" })
local FIRST_NUMBER = 0x10000

local Item = made("Item", nil, function(value)
	if type(value) == "userdata" then
		return value
	end
	local item = numbered[value]
	return item and native.item(item, "type") and item
end)

-- Who trains with a dummy marks it, for the scripts that ask.
local busy = {}
function Item:actor(is_busy)
	local number = native.item_number(self)
	if is_busy == nil then
		return busy[number] or false
	end
	busy[number] = is_busy or nil
	return true
end

-- Carpets may be laid under what is flat and blocks nothing.
function Item:canReceiveAutoCarpet()
	local kind = native.item(self, "type")
	return native.type(kind, "blocks") and native.type(kind, "layer") == "top" and not native.type(kind, "raised")
end

function Item:getUniqueId()
	local unique = native.item(self, "unique_id")
	if unique == nil then
		return nil
	end
	local number = unique ~= 0 and unique or FIRST_NUMBER + native.item_number(self)
	numbered[number] = self
	return number
end

function Item:isItem()
	return true
end

function Item:getId()
	return native.item(self, "type")
end

function Item:getActionId()
	return native.item(self, "action_id")
end

function Item:setActionId(id)
	return native.set_attribute(self, "action_id", id)
end

function Item:getCount()
	local kind = native.item(self, "type")
	return kind and (native.type(kind, "stackable") and native.item(self, "count") or 1)
end

function Item:getSubType()
	return native.item(self, "count")
end

function Item:getCharges()
	local kind = native.item(self, "type")
	return kind and (native.type(kind, "charged") and native.item(self, "count") or 0)
end

function Item:getFluidType()
	local kind = native.item(self, "type")
	return kind and (native.type(kind, "fluid") and native.item(self, "count") or 0)
end

function Item:getWeight()
	return native.item(self, "weight")
end

function Item:getTier()
	return native.attribute(self, "tier") or 0
end

function Item:setTier(tier)
	return native.set_attribute(self, "tier", tier)
end

function Item:getPosition()
	return position_of(native.item_position, self)
end

function Item:getTile()
	local position = self:getPosition()
	return position and Tile(position)
end

function Item:getParent()
	local holder = native.item_parent(self)
	if holder == "tile" then
		return self:getTile()
	end
	return old(holder)
end

function Item:getTopParent()
	return old(native.item_carrier(self)) or self:getTile()
end

function Item:getContainer()
	return native.item(self, "contains") and native.as_class(self, 4) or false
end

-- Attributes, by number or by the name Canary gives them.
local attributes = {
	aid = "action_id", uid = "unique_id", doorid = "house_door", actionid = "action_id",
	uniqueid = "unique_id", date = "written_at", writer = "written_by", pluralname = "plural",
	extradefense = "extra_defense", hitchance = "hit_chance", shootrange = "shoot_range",
	imbuement_slot = "imbuement_slots", opencontainer = "open_window",
	quicklootcontainer = "loot_categories", obtaincontainer = "obtain_categories",
	store = "store_time", store_inbox_category = "store_category", decaystate = "decaying",
}
local by_number = {}
local is_text = {
	description = true, text = true, written_by = true, name = true, article = true,
	plural = true, special = true, lootmessage_suffix = true, store_category = true,
}
for name, number in pairs(parts.constants) do
	local key = name:match("^ITEM_ATTRIBUTE_(.+)$")
	if key and number ~= 0 then
		key = key:lower()
		by_number[number] = attributes[key] or key
	end
end

local function attribute(key)
	if type(key) == "number" then
		return by_number[key]
	elseif type(key) == "string" then
		return attributes[key] or key
	end
end

function Item:getAttribute(key)
	local name = attribute(key)
	if not name then
		return nil
	end
	local value = native.attribute(self, name)
	if value == nil then
		if name == "charges" or name == "fluidtype" then
			return native.item(self, "count")
		end
		return is_text[name] and "" or 0
	end
	return value
end

function Item:hasAttribute(key)
	local name = attribute(key)
	if name == "charges" then
		-- Counted with the item, not kept among its attributes.
		local kind = native.item(self, "type")
		return kind ~= nil and (native.type(kind, "charged") or native.type(kind, "charges") > 0)
	end
	return name ~= nil and native.attribute(self, name) ~= nil
end

function Item:setAttribute(key, value)
	local name = attribute(key)
	if not name then
		return nil
	end
	if name == "duration" then
		native.set_lasting(self, math.max(1, math.floor((tonumber(value) or 0) / 1000)))
		return true
	elseif name == "decaying" and (not value or value == 0) then
		native.stop_fading(self)
		return true
	elseif name == "decaying" then
		native.resume_fading(self)
		return true
	elseif name == "charges" or name == "fluidtype" then
		return (native.become(self, native.item(self, "type"), value))
	end
	return native.set_attribute(self, name, is_text[name] and tostring(value) or tonumber(value))
end

function Item:removeAttribute(key)
	local name = attribute(key)
	return name ~= nil and native.set_attribute(self, name, nil)
end

function Item:getCustomAttribute(key)
	return native.attribute(self, "custom." .. tostring(key))
end

function Item:setCustomAttribute(key, value)
	return native.set_attribute(self, "custom." .. tostring(key), value)
end

function Item:removeCustomAttribute(key)
	return self:getCustomAttribute(key) ~= nil and native.set_attribute(self, "custom." .. tostring(key), nil)
end

function Item:getName()
	local kind = native.item(self, "type")
	return kind and (native.attribute(self, "name") or native.type(kind, "name"))
end

function Item:getArticle()
	local kind = native.item(self, "type")
	return kind and (native.attribute(self, "article") or native.type(kind, "article"))
end

function Item:remove(count)
	return (native.remove(self, count and count >= 0 and count or nil))
end

function Item:transform(id, sub_type)
	local kind = type_of(id)
	if not kind then
		return false
	elseif native.item(self, "type") == kind and not amount(sub_type) then
		return true
	end
	return (native.become(self, kind, amount(sub_type)))
end

function Item:moveTo(target)
	if type(target) == "table" then
		return (lay(self, target))
	end
	local class = native.class_of(target)
	if class == 2 then
		return (native.hand_over(self, target))
	elseif class == 4 then
		return (native.put_inside(self, target))
	end
	error("a position, a player or a container is expected", 2)
end

-- The engine starts the clock of what changes with time wherever it is put;
-- this is for one that was stopped.
function Item:decay()
	native.resume_fading(self)
	return true
end

function Item:clone()
	return native.copy(self)
end

local function has_property(kind, property)
	local fixed = not native.type(kind, "movable")
	if property == CONST_PROP_BLOCKSOLID then
		return native.type(kind, "blocks")
	elseif property == CONST_PROP_HASHEIGHT then
		return native.type(kind, "raised")
	elseif property == CONST_PROP_BLOCKPROJECTILE then
		return native.type(kind, "blocks_sight")
	elseif property == CONST_PROP_BLOCKPATH then
		return native.type(kind, "avoided")
	elseif property == CONST_PROP_MOVABLE then
		return not fixed
	elseif property == CONST_PROP_IMMOVABLEBLOCKSOLID then
		return fixed and native.type(kind, "blocks")
	elseif property == CONST_PROP_IMMOVABLEBLOCKPATH then
		return fixed and native.type(kind, "avoided")
	elseif property == CONST_PROP_NOFIELDBLOCKPATH then
		return native.type(kind, "avoided") and native.type(kind, "role") ~= "field"
	elseif property == CONST_PROP_IMMOVABLENOFIELDBLOCKPATH then
		return fixed and native.type(kind, "avoided") and native.type(kind, "role") ~= "field"
	end
	error("the property " .. tostring(property) .. " does not exist in Kinetix yet", 3)
end
classes.has_property = has_property

function Item:hasProperty(property)
	local kind = native.item(self, "type")
	return kind and has_property(kind, property)
end

------------------------------------------------------------------ containers

local Container = made("Container", "Item", function(value)
	local item = Item(value)
	return item and native.class_of(item) == 4 and item or nil
end)

function Container:getSize()
	return native.item(self, "size")
end

function Container:getCapacity()
	return native.item(self, "capacity")
end

Container.getMaxCapacity = Container.getCapacity

function Container:getEmptySlots(deep)
	if deep then
		return native.item(self, "free_places")
	end
	local capacity = native.item(self, "capacity")
	return capacity and math.max(0, capacity - native.item(self, "size"))
end

local function collect(items, deep, found)
	for _, item in ipairs(items or {}) do
		found[#found + 1] = old(item)
		if deep then
			collect(native.item_contents(item), deep, found)
		end
	end
	return found
end

function Container:getItems(deep)
	return collect(native.item_contents(self), deep, {})
end

function Container:getItemHoldingCount()
	return #self:getItems(true)
end

function Container:getItem(index)
	return old((native.item_contents(self) or {})[index + 1])
end

function Container:hasItem(item)
	for _, known in ipairs(self:getItems(true)) do
		if native.item_number(known) == native.item_number(item) then
			return true
		end
	end
	return false
end

function Container:getItemCountById(id, sub_type)
	local kind, count = type_of(id), 0
	for _, item in ipairs(self:getItems(true)) do
		if item:getId() == kind and (not amount(sub_type) or item:getSubType() == sub_type) then
			count = count + item:getCount()
		end
	end
	return count
end

function Container:addItem(id, count)
	local kind = type_of(id)
	local item = kind and native.create(kind, math.min(count or 1, native.type(kind, "stackable") and 100 or 65535))
	if not item then
		return nil
	end
	return native.put_inside(item, self) and old(item) or false
end

function Container:addItemEx(item)
	if not is_loose(item) then
		return nil
	end
	return code(native.put_inside(item, self))
end

------------------------------------------------------------------- teleports

local Teleport = made("Teleport", "Item", function(value)
	local item = Item(value)
	return item and native.class_of(item) == 5 and item or nil
end)

function Teleport:getDestination()
	local packed = native.attribute(self, "destination")
	if not packed then
		return Position()
	end
	return Position(math.floor(packed / 0x1000000), math.floor(packed / 0x100) % 0x10000, packed % 0x100)
end

function Teleport:setDestination(position)
	local x, y, z = classes.xyz(position)
	return native.set_attribute(self, "destination", x * 0x1000000 + y * 0x100 + z)
end

for number in pairs(classes.of_number) do
	classes.bind(number)
end

------------------------------------------------------------------ item types

local types = {}
local ItemType, type_meta
ItemType, type_meta = made("ItemType", nil, function(value)
	if type(value) == "userdata" then
		value = native.item(value, "type")
	end
	local id = type_of(value) or 0
	types[id] = types[id] or setmetatable({ id = id }, type_meta)
	return types[id]
end)

function type_meta.__eq(one, other)
	return one.id == other.id
end

facts = {
	getName = { "name", "" }, getPluralName = { "plural", "" }, getCharges = { "charges", 0 }, getArticle = { "article", "" }, getCapacity = { "capacity", 0 },
	isStackable = { "stackable", false }, isContainer = { "container", false },
	isFluidContainer = { "fluid", false }, isMovable = { "movable", false },
	isPickupable = { "takeable", false }, isBlocking = { "blocks", false },
	isMultiUse = { "aimed", false }, isQuiver = { "quiver", false },
	getDecayTime = { "decay", 0 }, getDecayId = { "decays_into", -1 },
	getTransformEquipId = { "worn_form", 0 }, getTransformDeEquipId = { "kept_form", 0 },
}
for name, fact in pairs(facts) do
	ItemType[name] = function(self)
		local value = native.type(self.id, fact[1])
		if value == nil then
			return fact[2]
		end
		return value
	end
end

for name, role in pairs({ isDoor = "door", isCorpse = "corpse", isKey = "key", isRune = "rune", isMagicField = "field" }) do
	ItemType[name] = function(self)
		return native.type(self.id, "role") == role
	end
end

local apart = {
	depot = ITEM_TYPE_DEPOT, mailbox = ITEM_TYPE_MAILBOX, trash = ITEM_TYPE_TRASHHOLDER, door = ITEM_TYPE_DOOR,
	field = ITEM_TYPE_MAGICFIELD, teleport = ITEM_TYPE_TELEPORT, bed = ITEM_TYPE_BED, key = ITEM_TYPE_KEY,
	reward_chest = ITEM_TYPE_REWARDCHEST, rune = ITEM_TYPE_RUNE,
}

-- What it is for, or else the category of the market it is in.
function ItemType:getType()
	local category = native.type(self.id, "category") or 0
	local plain = category == 0 and self:isContainer() and ITEM_TYPE_CONTAINER or category
	return apart[native.type(self.id, "role")] or plain
end

for name, fact in pairs({
	getAttack = "attack", getDefense = "defense", getExtraDefense = "extra_defense", getArmor = "armor",
	getWeaponType = "arm", getAmmoType = "ammunition", getHitChance = "hit_chance", getShootRange = "range",
	getClassification = "classification", getImbuementSlot = "imbuements", getRequiredLevel = "level",
}) do
	ItemType[name] = function(self)
		return native.type(self.id, fact) or 0
	end
end

function ItemType:getDestroyId()
	return native.type(self.id, "destroyed") or 0
end

-- Number of the character it is reserved for.
function Container:getCorpseOwner()
	return native.corpse_owner(self) or 0
end

function Player:canReceiveLoot()
	return native.earns_loot(self)
end

-- Seconds until it changes by itself: some between both.
function Item:setDuration(least, most)
	native.set_lasting(self, math.random(least, math.max(least, most or least)))
	return true
end

-- Where players choose whom they stop, the wall stops only those.
function Item:setExpertPvpFieldContext(creature)
	native.sign_wall(self, creature)
	return true
end

function Player:getContainerById(window)
	return old(native.window(self, window))
end

-- What an empty vial used on it is filled with.
function ItemType:getFluidSource()
	return native.type(self.id, "source")
end

function ItemType:isWeapon()
	local arm = self:getWeaponType()
	return arm ~= WEAPON_NONE and arm ~= WEAPON_SHIELD and arm ~= WEAPON_AMMO
end

function ItemType:isReadable()
	return native.type(self.id, "readable") or false
end

function ItemType:isWritable()
	return native.type(self.id, "writable") or false
end

function ItemType:getDescription()
	return native.type(self.id, "description") or ""
end

function Item:getDescription(distance)
	return native.describe_item(self, distance or 0) or ""
end

function Item:getClassification()
	return native.type(native.item(self, "type"), "classification") or 0
end

function Creature:getDescription(distance)
	return native.describe_creature(self) or ""
end

function ItemType:getId()
	return self.id
end

function ItemType:getWeight(count)
	return (native.type(self.id, "weight") or 0) * math.max(1, count or 1)
end

function ItemType:getStackSize()
	return self:isStackable() and 100 or 1
end

function ItemType:isGroundTile()
	return native.type(self.id, "layer") == "ground"
end

function ItemType:hasSubType()
	return has_amount(self.id) or false
end

------------------------------------------------------- vocations and groups

local vocations = {
	[0] = { "None", 0, 0 }, { "Sorcerer", 1, 3 }, { "Druid", 2, 4 }, { "Paladin", 3, 2 }, { "Knight", 4, 1 },
	{ "Master Sorcerer", 1, 13 }, { "Elder Druid", 2, 14 }, { "Royal Paladin", 3, 12 }, { "Elite Knight", 4, 11 },
	{ "Monk", 9, 5 }, { "Exalted Monk", 9, 15 },
}
local vocation_meta
local Vocation
Vocation, vocation_meta = made("Vocation", nil, function(value)
	if type(value) == "string" then
		for id = 0, #vocations do
			if vocations[id][1]:lower() == value:lower() then
				value = id
			end
		end
	end
	return vocations[value] and setmetatable({ id = value }, vocation_meta) or nil
end)

function vocation_meta.__eq(one, other)
	return one.id == other.id
end

function Vocation:getId()
	return self.id
end

function Vocation:getName()
	return vocations[self.id][1]
end

local vowels = { ["Elder Druid"] = true, ["Elite Knight"] = true, ["Exalted Monk"] = true }
function Vocation:getDescription()
	local name = self:getName()
	return self.id == 0 and "none" or (vowels[name] and "an " or "a ") .. name:lower()
end

function Vocation:getBaseId()
	return vocations[self.id][2]
end

function Vocation:getClientId()
	return vocations[self.id][3]
end

function Item:getPluralName()
	return ItemType(self:getId()):getPluralName()
end

local groups = { "player", "tutor", "senior tutor", "gamemaster", "community manager", "god" }
local group_meta
local Group
Group, group_meta = made("Group", nil, function(id)
	return groups[id] and setmetatable({ id = id }, group_meta) or nil
end)

function Group:getId()
	return self.id
end

function Group:getName()
	return groups[self.id]
end

function Group:getAccess()
	return self.id >= 4
end

-- What each group may do, by the first one that may. Gamemasters only watch:
-- they do not fight or carry things, which those above them do.
local allowed, watching = {}, {}
for least, names in pairs({
	[2] = "TalkOrangeHelpChannel",
	[3] = "CanTalkRedPrivate CanTalkRedChannel",
	[4] = "CannotAttackPlayer CannotBeAttacked CanSenseInvisibility IgnoredByMonsters IgnoredByNpcs \
		NotGainInFight HasNoExhaustion CanAlwaysLogin CanBroadcast CannotBeBanned CannotBePushed \
		NotGainExperience NotGainMana NotGainHealth NotGainSkill SetMaxSpeed SpecialVIP \
		IgnoreProtectionZone IsAlwaysPremium",
	[5] = "CanConvinceAll CanSummonAll CanIllusionAll HasInfiniteMana HasInfiniteSoul CanEditHouses \
		HasInfiniteCapacity CanPushAllCreatures CanTalkRedChannelAnonymous IgnoreSpellCheck \
		IgnoreWeaponCheck",
	[6] = "CanMapClickTeleport",
}) do
	for name in names:gmatch("%S+") do
		allowed[_G[name]] = least
		-- Scripts also have them by this name, which nothing else defines.
		_G["PlayerFlag_" .. name] = _G[name]
	end
end
for name in ("CannotUseCombat CannotAttackMonster CannotUseSpells CannotPickupItem NotGenerateLoot"):gmatch("%S+") do
	watching[_G[name]] = true
	_G["PlayerFlag_" .. name] = _G[name]
end

function Group:hasFlag(flag)
	if watching[flag] then
		return self.id == 4
	end
	local least = allowed[flag]
	return least ~= nil and self.id >= least
end

-- None has a limit of its own.
function Group:getMaxDepotItems()
	return 0
end
