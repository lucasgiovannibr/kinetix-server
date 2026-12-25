-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- How Canary's scripts register themselves, keep values and write to the log.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old = classes.old

local ignored = {} -- events that nothing calls yet, by name
parts.ignored = ignored

local function ignore(name)
	ignored[name] = (ignored[name] or 0) + 1
end

parts.ignore = ignore

-- A class whose objects collect what is told to them until `register`.
local function recorder(name, start)
	local methods, meta
	methods, meta = classes.make(name, nil, function(...)
		local object = setmetatable({ keys = {} }, meta)
		if start then
			start(object, ...)
		end
		return object
	end)
	meta.has_objects = true
	return methods
end

local function marks(methods, names)
	for name, mark in pairs(names) do
		methods[name] = function(self, ...)
			for _, value in ipairs({ ... }) do
				table.insert(self.keys, { mark, value })
			end
			return true
		end
	end
end

local function answer(event, object, run, code)
	local number = kinetix.keep(run, code)
	for _, key in ipairs(object.keys) do
		-- Whoever registered first keeps it, such as a script already rewritten
		-- for this server.
		native.answer(event, key[1], key[2], number, object.far or false)
	end
	return true
end

-- What Canary gives in the place of a target when there is none.
local function nothing()
	return { uid = 0, itemid = 0, actionid = 0, type = 0 }
end

--------------------------------------------------------------------- actions

local Action = recorder("Action")
marks(Action, { id = "type", aid = "action_id", uid = "unique_id", position = "position" })

function Action:onUse(run)
	rawset(self, "call", run)
end

function Action:allowFarUse(far)
	rawset(self, "far", far)
	return true
end

function Action:blockWalls()
	return true
end
Action.checkFloor = Action.blockWalls

function Action:register()
	local run = rawget(self, "call")
	if not run then
		error("the action has no onUse", 2)
	end
	return answer("use", self, function(player, item, x, y, z, target, to_x, to_y, to_z)
		return run(old(player), old(item), Position(x, y, z), old(target) or nothing(), Position(to_x, to_y, to_z), false)
	end, run)
end

-------------------------------------------------------------------- movements

local MoveEvent = recorder("MoveEvent")
marks(MoveEvent, { id = "type", aid = "action_id", uid = "unique_id", position = "position" })

function MoveEvent:type(kind)
	rawset(self, "kind", kind:lower())
	return true
end

for _, name in ipairs({ "onStepIn", "onStepOut", "onEquip", "onDeEquip", "onAddItem", "onRemoveItem" }) do
	MoveEvent[name] = function(self, run)
		rawset(self, "call", run)
	end
end

for _, name in ipairs({ "slot", "level", "magicLevel", "premium", "vocation" }) do
	MoveEvent[name] = function()
		return true
	end
end

local steps = { stepin = "step_in", stepout = "step_out" }

local function place_of(x, y, z)
	return Position(x, y, z)
end

local others = {
	additem = function(self, run)
		return answer("laid", self, function(moved, item, x, y, z)
			return run(old(moved), old(item) or nothing(), place_of(x, y, z))
		end, run)
	end,
	removeitem = function(self, run)
		return answer("lifted", self, function(moved, _, x, y, z)
			return run(old(moved), place_of(x, y, z))
		end, run)
	end,
	equip = function(self, run)
		return answer("worn", self, function(player, item, slot)
			return run(old(player), old(item), slot, false)
		end, run)
	end,
	deequip = function(self, run)
		return answer("taken_off", self, function(player, item, slot)
			return run(old(player), old(item), slot, false)
		end, run)
	end,
}

function MoveEvent:register()
	local kind, run = rawget(self, "kind"), rawget(self, "call")
	if others[kind] and run then
		return others[kind](self, run)
	end
	if not steps[kind] or not run then
		ignore("movement " .. tostring(kind))
		return true
	end
	return answer(steps[kind], self, function(creature, item, x, y, z, from_x, from_y, from_z)
		return run(old(creature), old(item) or nothing(), Position(x, y, z), Position(from_x, from_y, from_z))
	end, run)
end

--------------------------------------------------------------------- commands

local ranks = {
	normal = 1, tutor = 2, ["senior tutor"] = 3, gamemaster = 4, gm = 4,
	["community manager"] = 5, cm = 5, god = 6,
}

local TalkAction = recorder("TalkAction", function(self, ...)
	rawset(self, "words", { ... })
end)

function TalkAction:onSay(run)
	rawset(self, "call", run)
end

function TalkAction:groupType(group)
	rawset(self, "rank", ranks[group] or tonumber(group))
	return true
end

function TalkAction:separator(text)
	rawset(self, "parted", text)
	return true
end

function TalkAction:setDescription(text)
	rawset(self, "description", text)
	return true
end

function TalkAction:getDescription()
	return rawget(self, "description") or ""
end

function TalkAction:getName()
	return table.concat(rawget(self, "words"), ", ")
end

function TalkAction:getGroupType()
	return rawget(self, "rank") or 0
end

local commands = {}

-- Those that work.
function Game.getTalkActions()
	local list = {}
	for _, it in ipairs(commands) do
		if kinetix.can_run(it.number) then
			list[#list + 1] = it.command
		end
	end
	return list
end

function TalkAction:register()
	local run, rank = rawget(self, "call"), rawget(self, "rank")
	if not run or not rank then
		error("the command " .. self:getName() .. " has no onSay or no groupType", 2)
	end
	local number = kinetix.keep(function(player, word, rest)
		parts.money.with_names(player, function()
			run(old(player), word, rest, TALKTYPE_SAY)
		end)
		return true
	end, run)
	commands[#commands + 1] = { command = self, number = number }
	for _, list in ipairs(rawget(self, "words")) do
		for word in list:gmatch("[^,;]+") do
			native.answer_word(word:match("^%s*(.-)%s*$"), number, rank)
		end
	end
	return true
end

------------------------------------------------------------- the whole server

local periods = {}

function kinetix.hooks.period(period)
	for _, it in ipairs(periods) do
		if kinetix.can_run(it.number) then
			local ok, problem = pcall(it.run, period, (getWorldLight()))
			if not ok then
				native.log("error", "script error in onPeriodChange: " .. tostring(problem))
			end
		end
	end
end

function getWorldTime()
	return native.time_of_day()
end

function getWorldLight()
	return native.daylight()
end

local GlobalEvent = recorder("GlobalEvent", function(self, name)
	rawset(self, "name", name)
end)

for method, kind in pairs({
	onThink = "think", onTime = "time", onStartup = "startup", onShutdown = "shutdown",
	onRecord = "record", onSave = "save", onPeriodChange = "periodchange",
}) do
	GlobalEvent[method] = function(self, run)
		rawset(self, "call", run)
		rawset(self, "kind", kind)
	end
end

function GlobalEvent:type()
	return true
end

function GlobalEvent:interval(delay)
	rawset(self, "delay", delay)
	return true
end

function GlobalEvent:time(text)
	local hour, minute, second = text:match("^(%d+):(%d+):?(%d*)$")
	hour, minute, second = tonumber(hour), tonumber(minute), tonumber(second) or 0
	if not hour or hour > 23 or minute > 59 or second > 59 then
		error("the hour '" .. text .. "' does not exist", 2)
	end
	rawset(self, "at", { hour, minute, second })
	return true
end

function GlobalEvent:register()
	local kind, run = rawget(self, "kind"), rawget(self, "call")
	local at, delay = rawget(self, "at"), rawget(self, "delay")
	if kind == "startup" or kind == "shutdown" then
		kinetix.listen(kind, run)
	elseif kind == "periodchange" then
		periods[#periods + 1] = { run = run, number = kinetix.keep(run) }
	elseif kind == "time" and at then
		kinetix.daily(at[1], at[2], at[3], run)
	elseif kind == "think" and delay and delay > 0 then
		kinetix.every(delay, function()
			-- Returning anything but true stops it, as in Canary.
			return run(delay) == true
		end, run)
	else
		ignore("global " .. tostring(kind))
	end
	return true
end

--------------------------------------------------------------- each creature

local CreatureEvent = recorder("CreatureEvent", function(self, name)
	rawset(self, "name", name)
end)

function CreatureEvent:type(kind)
	rawset(self, "kind", kind:lower())
	return true
end

for name in pairs(classes.known.CreatureEvent) do
	if name:sub(1, 2) == "on" then
		CreatureEvent[name] = function(self, run)
			rawset(self, "call", run)
		end
	end
end

local by_name = {} -- those that follow the creatures registered for them
parts.creature_events = by_name

-- What the engine must be asked to tell; it always tells of the others.
local heeded = { think = "think", healthchange = "hurt", manachange = "hurt", preparedeath = "dying" }
parts.heeded = heeded
local followed = { think = true, healthchange = true, manachange = true, preparedeath = true, death = true, kill = true, advance = true, modalwindow = true }

function CreatureEvent:register()
	local kind, run = rawget(self, "kind"), rawget(self, "call")
	if not run then
		ignore("creature event without a function")
	elseif kind == "login" or kind == "logout" then
		kinetix.listen(kind, function(player)
			return run(old(player)) == true
		end, run)
	elseif followed[kind] then
		by_name[rawget(self, "name"):lower()] = { kind = kind, run = run, number = kinetix.keep(run) }
	else
		ignore("creature " .. tostring(kind))
	end
	return true
end

local follows = {} -- names of events, by number of the creature

function Creature:registerEvent(name)
	local number, event = native.creature(self, "number"), by_name[name:lower()]
	if not number or not event then
		return false
	end
	follows[number] = follows[number] or {}
	follows[number][name:lower()] = true
	if heeded[event.kind] and kinetix.can_run(event.number) then
		native.heed(self, heeded[event.kind], true)
	end
	return true
end

function Creature:unregisterEvent(name)
	local number = native.creature(self, "number")
	local names = number and follows[number]
	if not names or not names[name:lower()] then
		return false
	end
	names[name:lower()] = nil
	return true
end

-- Runs in turn the functions of a kind that follow a creature. One with an
-- error does not stop the others.
local function each_event(who, kind, call)
	local seen = {}
	local function run(name)
		local event = by_name[name:lower()]
		if event and event.kind == kind and not seen[name:lower()] and kinetix.can_run(event.number) then
			seen[name:lower()] = true
			local ok, reason = pcall(call, event.run)
			if not ok then
				native.log("error", ("script error in %s: %s"):format(name, tostring(reason)))
			end
		end
	end
	local known = parts.monsters.kind_of(who)
	for _, name in ipairs(known and known.events or {}) do
		run(name)
	end
	local names = {}
	for name in pairs(follows[native.creature(who, "number") or 0] or {}) do
		names[#names + 1] = name
	end
	table.sort(names)
	for _, name in ipairs(names) do
		run(name)
	end
end

parts.each_event = each_event

-- How often the engine tells that time went by.
local THINKS_EVERY = 1000

function kinetix.hooks.think(who)
	parts.monsters.think(who, THINKS_EVERY)
	parts.npcs.think(who, THINKS_EVERY)
	if native.creature(who, "character") then
		parts.callbacks("playerOnThink", old(who), THINKS_EVERY)
	end
	each_event(who, "think", function(run)
		local creature = old(who)
		if creature then
			run(creature, THINKS_EVERY)
		end
	end)
end

-- What takes mana is told apart from what takes health. Both parts of a blow
-- are of the same sort: only the first can be something that drains.
function kinetix.hooks.hurt(who, by, one, first, two, second, origin)
	first, second = parts.taints.hurt(who, by, one, first, two, second, origin)
	each_event(who, one == COMBAT_MANADRAIN and "manachange" or "healthchange", function(run)
		local creature = old(who)
		if not creature then
			return
		end
		local new_first, new_one, new_second, new_two = run(creature, old(by), first, one, second, two, origin)
		if new_first ~= nil then
			-- What is no number means none, as when it tells that it is done.
			new_first = type(new_first) == "number" and new_first or 0
			new_second = type(new_second) == "number" and new_second or 0
			first, one = math.abs(new_first), new_one or one
			second, two = math.abs(new_second), new_two or two
		end
	end)
	return one, first, two, second
end

function kinetix.hooks.dying(who, by)
	local dies = true
	each_event(who, "preparedeath", function(run)
		local creature = old(who)
		if creature and run(creature, old(by), 0) ~= true then
			dies = false
		end
	end)
	return dies
end

local function leader(who)
	return who and (native.master_of(who) or who)
end

function kinetix.hooks.death(who, corpse, killer, worst)
	local lead = leader(killer)
	local body = corpse and parts.monsters.kind_of(who) and old(corpse)
	-- Some leave nothing, or nothing that could be opened. What the strongest
	-- leave waits in the reward chest of each one.
	if body and body:isContainer() and not native.is_barren(who) and not old(who):getType():isRewardBoss() then
		parts.callbacks("monsterOnDropLoot", old(who), body)
		parts.callbacks("monsterPostDropLoot", old(who), body)
	end
	parts.bosses.fell(who)
	parts.hazard.fell(who)
	each_event(who, "death", function(run)
		run(old(who), old(corpse), old(killer), old(worst), false, false)
	end)
	for _, one in ipairs({ lead or false, worst ~= lead and worst or false }) do
		if one and native.creature(one, "character") then
			each_event(one, "kill", function(run)
				run(old(one), old(who), one == lead)
			end)
			-- Only monsters count for tasks, and not those of the soulpit.
			if native.monster_key(who) and not native.is_soul(who) then
				parts.callbacks("playerOnKill", old(one), old(who), one == lead)
			end
		end
	end
	if native.monster_key(who) then
		parts.monsters.leave(who)
	end
	follows[native.creature(who, "number") or 0] = nil
end

function kinetix.hooks.advance(who, skill, from, to)
	each_event(who, "advance", function(run)
		run(old(who), skill or SKILL_LEVEL, from, to)
	end)
end

-- A player who comes back starts with none, as the scripts register them on
-- each login. Creatures that left otherwise are forgotten from time to time.
kinetix.listen("login", function(who)
	follows[native.creature(who, "number") or 0] = nil
end, function() end)

local FORGETS_EVERY = 60000
local function forget()
	kinetix.after(FORGETS_EVERY, forget)
	for number in pairs(follows) do
		if not native.numbered(number) then
			follows[number] = nil
		end
	end
end
kinetix.listen("startup", forget, function() end)

---------------------------------------------------------------- whole systems

-- Every one of them can be given a function; `EventCallback.register` tells
-- which ones are called.
function Game.getEventCallbacks()
	return setmetatable({}, {
		__index = function(_, name)
			return function(self, run)
				rawset(self, name, run)
			end
		end,
	})
end

----------------------------------------------------------------------- later

-- Only if the player is still there by then.
function addPlayerEvent(run, delay, player, ...)
	player = Player(player)
	if not player then
		return false
	end
	return addEvent(function(number, ...)
		local there = Player(number)
		if there then
			run(there, ...)
		end
	end, delay, player:getId(), ...)
end

function addEvent(run, delay, ...)
	if type(run) ~= "function" then
		error("addEvent needs a function", 2)
	end
	return kinetix.after(math.max(100, tonumber(delay) or 0), run, ...)
end

function stopEvent(number)
	return type(number) == "number" and kinetix.cancel(number)
end

function systemTime()
	return os.time() * 1000
end

function isValidUID(uid)
	return Creature(uid) ~= nil or Item(uid) ~= nil
end

function reportError(text)
	native.log("error", tostring(text))
end

function debugPrint(text)
	native.log("debug", tostring(text))
end

function createTable()
	return {}
end

--------------------------------------------------------------------- values

local store_meta
local KV
KV, store_meta = classes.make("KV")
store_meta.has_objects = true

-- Values under names, of a player or of the world, inside a scope.
function parts.store(owner, scope)
	return setmetatable({ owner = owner, scope = scope }, store_meta)
end

local function keep(owner, name, value)
	local done = native.set_data(owner, name, value)
	parts.on_kept(owner, name)
	return done
end

function KV:scoped(name)
	return parts.store(self.owner, self.scope .. tostring(name) .. ".")
end

function KV:get(name)
	return native.data(self.owner, self.scope .. tostring(name))
end

function KV:set(name, value)
	return keep(self.owner, self.scope .. tostring(name), value)
end

function KV:remove(name)
	return keep(self.owner, self.scope .. tostring(name), nil)
end

function KV:keys(prefix)
	local names = native.data_names(self.owner, self.scope .. (prefix or ""))
	for index, name in ipairs(names) do
		names[index] = name:sub(#self.scope + 1)
	end
	return names
end

-- `kv.get(name)`, `kv:get(name)` and `KV.get(name)` all mean the world.
local world = parts.store(nil, "")
local kv, kv_meta = classes.make("kv")
kv_meta.has_objects = true
for _, name in ipairs({ "scoped", "get", "set", "remove", "keys" }) do
	local method = KV[name]
	KV[name] = function(first, ...)
		if getmetatable(first) == KV and first ~= KV then
			return method(first, ...)
		elseif first == kv or first == KV then
			return method(world, ...)
		end
		return method(world, first, ...)
	end
	kv[name] = KV[name]
end

------------------------------------------------------------------------- log

local logger, logger_meta = classes.make("logger")
logger_meta.has_objects = true

local function written(text, ...)
	local values, index = { ... }, 0
	return (tostring(text):gsub("{[^{}]*}", function()
		index = index + 1
		return tostring(values[index])
	end))
end

for _, level in ipairs({ "error", "warn", "info", "debug", "trace" }) do
	logger[level] = function(...)
		-- What was news to Canary is a detail here.
		native.log(level == "info" and "debug" or level, written(...))
	end
end

Spdlog = logger

-------------------------------------------------------------------- settings

local configKeys, keys_meta = classes.make("configKeys")
keys_meta.has_objects = true
setmetatable(configKeys, {
	__index = function(_, name)
		return parts.settings[name] and name or nil
	end,
})

local configManager, manager_meta = classes.make("configManager")
manager_meta.has_objects = true
parts.config = {}

local function setting(name)
	local known = parts.settings[name]
	if not known then
		error("the setting " .. tostring(name) .. " does not exist", 3)
	end
	-- These are in the configuration of the server.
	if name == configKeys.WORLD_TYPE then
		return native.realm()
	end
	local of_world = native.world_setting(name)
	if of_world ~= nil then
		return of_world
	end
	local value = parts.config[known[1]]
	if value == nil then
		return known[2]
	end
	return value
end

function configManager.getString(name)
	return tostring(setting(name))
end

function configManager.getNumber(name)
	return tonumber(setting(name)) or 0
end
configManager.getFloat = configManager.getNumber

function configManager.getBoolean(name)
	local value = setting(name)
	return value == true or value == "true" or value == "yes" or value == 1
end
