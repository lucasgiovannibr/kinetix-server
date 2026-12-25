-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- The API of this server. Scripts see what `environment` holds and nothing
-- else; the bridge builds the old names on top of the same functions.
local native, check = ...

local PLAYER, ITEM = 0, 1

-- A script that catches every error would also go on after it was stopped for
-- never ending. Once the server gives up on it, nothing may hold that back.
local try = pcall
do
	local function unless_lost(ok, ...)
		if not ok and native.is_lost() then
			error((...), 0)
		end
		return ok, ...
	end
	local wide_try, resume = xpcall, coroutine.resume
	function pcall(...)
		return unless_lost(try(...))
	end
	function xpcall(...)
		return unless_lost(wide_try(...))
	end
	function coroutine.resume(...)
		return unless_lost(resume(...))
	end
	-- It could take the watch away.
	jit, package.loaded.jit = nil, nil
end

local kinetix = { native = native, check = check, events = {}, hooks = {}, after_loading = {} }

local handlers = {} -- by number: { run, code, file }
local timers = {} -- by number: { run, count, ... }
local listeners = { login = {}, logout = {}, startup = {}, shutdown = {} }
local current -- file being run
local report = { files = 0, broken = {} }
local chunks = {} -- compiled files, until loading ends

----------------------------------------------------------------------- checks

local function fail(text, ...)
	error(text:format(...), 3)
end

local function whole(value, name, first, last)
	if type(value) ~= "number" or value % 1 ~= 0 or value < first or value > last then
		error(("%s must be a whole number from %d to %d"):format(name, first, last), 3)
	end
	return value
end

local function place(value, name)
	if type(value) ~= "table" or not (value.x and value.y and value.z) then
		error((name or "position") .. " must be a position", 3)
	end
	return value.x, value.y, value.z
end

local function options(given, known, name)
	if type(given) ~= "table" then
		error(name .. " needs a table of options", 3)
	end
	for option in pairs(given) do
		if not known[option] then
			error(("%s has no option '%s'"):format(name, tostring(option)), 3)
		end
	end
	if type(given.run) ~= "function" then
		error(name .. " needs a function in 'run'", 3)
	end
end

local function each(value)
	if type(value) == "table" and value.x == nil then
		return ipairs(value)
	end
	return ipairs({ value })
end

-------------------------------------------------------------------- handlers

-- Keeps a function for the engine to call. `code` is the one the script
-- wrote, when `run` only prepares its arguments.
function kinetix.keep(run, code)
	local number = #handlers + 1
	handlers[number] = { run = run, code = code or run, file = current }
	return number
end

function kinetix.run(number, ...)
	return handlers[number].run(...)
end

function kinetix.file()
	return current
end

function kinetix.listen(event, run, code)
	local list = listeners[event]
	list[#list + 1] = kinetix.keep(run, code)
end

function kinetix.can_run(number)
	return not handlers[number].waiting
end

-- One bad script must not keep the others from hearing the event.
local function all(event, ...)
	local answer = true
	for _, number in ipairs(listeners[event]) do
		if not handlers[number].waiting then
			native.next_script()
			local ok, result = try(handlers[number].run, ...)
			if not ok then
				native.next_script()
				native.log("error", ("script error in %s: %s"):format(event, tostring(result)))
			elseif result == false then
				answer = false
			end
		end
	end
	return answer
end

for event in pairs(listeners) do
	kinetix.events[event] = kinetix.keep(function(...)
		return all(event, ...)
	end)
end

kinetix.events.timer = kinetix.keep(function(number)
	local timer = timers[number]
	timers[number] = nil
	if timer then
		timer.run(unpack(timer, 1, timer.count))
	end
	return true
end)

-- What happens to creatures. Each has one answer, given by the bridge.
for _, event in ipairs({ "say", "cast", "weapon", "think", "born", "hurt", "dying", "death", "advance", "region", "echo", "period", "heard", "party", "parted", "buying", "sold", "packet", "store", "named", "attacked", "struck" }) do
	kinetix.events[event] = kinetix.keep(function(...)
		local run = kinetix.hooks[event]
		if run then
			return run(...)
		end
	end)
end

-- Runs a function after some milliseconds. The number returned cancels it.
function kinetix.after(delay, run, ...)
	if type(run) ~= "function" then
		fail("a function is expected to run later")
	end
	local number = native.start_timer(delay)
	timers[number] = { run = run, count = select("#", ...), ... }
	return number
end

function kinetix.cancel(number)
	local known = timers[number] ~= nil
	timers[number] = nil
	return known
end

-- Runs a function again and again. An error does not stop the next times.
function kinetix.every(delay, run, code)
	local number = kinetix.keep(run, code)
	local function again()
		kinetix.after(delay, again)
		if kinetix.can_run(number) and run() == false then
			-- Told to stop.
			handlers[number].waiting = true
		end
	end
	kinetix.listen("startup", function()
		kinetix.after(delay, again)
	end, function() end)
end

-- Runs a function every day at an hour.
function kinetix.daily(hour, minute, second, run, code)
	local number = kinetix.keep(run, code)
	local function schedule()
		local now = os.time()
		local at = os.date("*t", now)
		at.hour, at.min, at.sec, at.isdst = hour, minute, second, nil
		local when = os.time(at)
		if when <= now then
			at.day = at.day + 1
			when = os.time(at)
		end
		kinetix.after((when - now) * 1000, function()
			schedule()
			if kinetix.can_run(number) then
				run(os.time())
			end
		end)
	end
	kinetix.listen("startup", schedule, function() end)
end

------------------------------------------------------------------- positions

local Position = {}
Position.__index = Position

function Position.__eq(one, other)
	return one.x == other.x and one.y == other.y and one.z == other.z
end

function Position.__tostring(self)
	return ("(%d, %d, %d)"):format(self.x, self.y, self.z)
end

local function position(x, y, z)
	return x and setmetatable({ x = x, y = y, z = z }, Position)
end

function Position:offset(x, y, z)
	return position(self.x + x, self.y + y, self.z + (z or 0))
end

-- Tiles between two positions of a floor; nothing across floors.
function Position:distance(other)
	if self.z == other.z then
		return math.max(math.abs(self.x - other.x), math.abs(self.y - other.y))
	end
end

---------------------------------------------------------------------- objects

local function class(number, members)
	native.set_finder(number, function(_, name)
		local member = members[name]
		if member == nil then
			error(("there is no '%s' here"):format(tostring(name)), 2)
		end
		return member
	end)
	return members
end

local function facts(members, ask, names)
	for name in names:gmatch("%S+") do
		members[name] = function(self)
			return ask(self, name)
		end
	end
end

local Player = class(PLAYER, {})
facts(Player, native.creature, [[
	name health max_health mana max_mana level experience vocation soul magic_level
	capacity free_capacity free_places rank character premium_until is_premium last_login rewards
	direction speed
]])

function Player:exists()
	return native.creature(self, "name") ~= nil
end

function Player:is_player()
	return native.creature(self, "character") ~= nil
end

function Player:is_item()
	return false
end

function Player:position()
	return position(native.creature_position(self))
end

-- Shows the window where a player chooses how it looks.
function Player:open_wardrobe()
	native.open_wardrobe(self)
end

function Player:set_vocation(vocation)
	native.set_vocation(self, whole(vocation, "vocation", 0, 10))
end

-- Kinds: event, failure, look, status, login, loot, trade, report...
function Player:message(text, kind)
	local ok, reason = native.tell(self, kind or "event", text)
	return ok or fail("%s", reason)
end

-- Tells why something is not possible.
function Player:refuse(text)
	return native.tell(self, "failure", text)
end

function Player:say(text, at)
	return native.say(self, text, at)
end

function Player:teleport(to)
	return native.teleport(self, place(to))
end

function Player:turn(direction)
	return native.turn(self, direction)
end

-- Gives items: a type and an amount, or a list of them. All or nothing;
-- returns the items, or nothing and the reason.
function Player:give(what, count)
	if type(what) ~= "table" then
		what = { { what, count or 1 } }
	end
	return native.give(self, what)
end

-- Takes items of a type: all or nothing.
function Player:take(kind, count)
	return native.take(self, kind, count or 1)
end

function Player:carries(kind)
	return native.carried(self, kind)
end

function Player:worn(slot)
	return native.worn(self, slot)
end

-- Keeps the player from speaking for some seconds; zero ends it. False for
-- those of the staff, who cannot be silenced.
function Player:silence(seconds)
	return native.silence(self, "everywhere", whole(seconds, "seconds", 0, 2 ^ 31))
end

-- Seconds left until it may speak again.
function Player:silent_for()
	return native.silent_for(self, "everywhere")
end

-- What scripts keep about the player. It is saved together with the items.
function Player:data(name)
	return native.data(self, name)
end

function Player:set_data(name, value)
	return native.set_data(self, name, value)
end

local Item = class(ITEM, {})
facts(Item, native.item, "type count action_id unique_id weight size capacity free_places")

function Item:exists()
	return native.item(self, "type") ~= nil
end

function Item:is_player()
	return false
end

function Item:is_item()
	return true
end

function Item:name()
	local kind = self:type()
	return kind and native.type(kind, "name")
end

function Item:position()
	return position(native.item_position(self))
end

function Item:carrier()
	return native.item_carrier(self)
end

function Item:contents()
	return native.item_contents(self)
end

-- Turns into another type, keeping everything else about it.
function Item:become(kind, count)
	local ok, reason = native.become(self, kind, count)
	return ok, reason
end

-- Puts it on a tile, wherever it is now.
function Item:move_to(position)
	return native.lay_down(self, place(position))
end

function Item:remove(count)
	return native.remove(self, count)
end

function Item:attribute(name)
	return native.attribute(self, name)
end

function Item:set_attribute(name, value)
	return native.set_attribute(self, name, value)
end

local Tile = {}
Tile.__index = Tile

-- The first item of a type, from the top down.
function Tile:item(kind)
	local x, y, z = place(self.position)
	local types = native.tile_types(x, y, z)
	for index = #types, 1, -1 do
		if types[index] == kind then
			return native.tile_item(x, y, z, index)
		end
	end
end

function Tile:items()
	return native.tile_items(place(self.position))
end

function Tile:creatures()
	return native.tile_creatures(place(self.position))
end

-- Whether someone could stand there.
function Tile:is_free()
	local x, y, z = place(self.position)
	return native.tile_is(x, y, z, "ground") and not native.tile_is(x, y, z, "blocked")
end

--------------------------------------------------------------------- world

local world = {}

function world.position(x, y, z)
	return position(whole(x, "x", 0, 65535), whole(y, "y", 0, 65535), whole(z, "z", 0, 15))
end

function world.tile(at)
	if native.tile_exists(place(at)) then
		return setmetatable({ position = position(place(at)) }, Tile)
	end
end

-- Creates an item on a tile.
function world.create(kind, count, at)
	local x, y, z = place(at)
	local item = native.create(kind, count or 1)
	if not item then
		return nil, "there is no such type"
	end
	local ok, reason = native.lay_down(item, x, y, z)
	if ok then
		return item
	end
	return nil, reason
end

function world.effect(at, effect, only)
	local x, y, z = place(at)
	native.effect(x, y, z, effect, only)
end

function world.sound(at, sound, only)
	local x, y, z = place(at)
	native.sound(x, y, z, sound, only)
end

world.players = native.players
world.name = native.world_name

-- Names of the creature and of the boss of the day.
function world.boosted()
	local names = native.boosted_names()
	return names[1], names[2]
end
world.player_named = native.player_named

function world.data(name)
	return native.data(nil, name)
end

function world.set_data(name, value)
	return native.set_data(nil, name, value)
end

---------------------------------------------------------------------- events

local on = {}
local marks = { "position", "unique_id", "action_id", "type" }

local function answer(event, given, number, name)
	local asked = false
	for _, mark in ipairs(marks) do
		if given[mark] ~= nil then
			for _, key in each(given[mark]) do
				asked = true
				if not native.answer(event, mark, key, number, given.far or false) then
					error(("%s: another script answers for %s %s"):format(name, mark, tostring(key)), 3)
				end
			end
		end
	end
	if not asked then
		error(name .. " needs a position, unique_id, action_id or type", 3)
	end
end

local on_use = { position = 1, unique_id = 1, action_id = 1, type = 1, far = 1, run = 1 }

-- `run` receives what is used, by whom and on what. Returning false leaves the
-- item to its common use, such as opening.
function on.use(given)
	options(given, on_use, "on.use")
	local run = given.run
	local number = kinetix.keep(function(player, item, _, _, _, target, x, y, z)
		return run({
			player = player,
			item = item,
			target = target,
			at = target and position(x, y, z) or nil,
		}) ~= false
	end, run)
	answer("use", given, number, "on.use")
end

local on_step = { position = 1, unique_id = 1, action_id = 1, type = 1, run = 1 }

local function step(event)
	return function(given)
		options(given, on_step, "on." .. event)
		local run = given.run
		local number = kinetix.keep(function(creature, item, x, y, z, from_x, from_y, from_z)
			run({
				creature = creature,
				item = item,
				position = position(x, y, z),
				from = position(from_x, from_y, from_z),
			})
			return true
		end, run)
		answer(event, given, number, "on." .. event)
	end
end

on.step_in = step("step_in")
on.step_out = step("step_out")

-- Commands; `access` is the lowest rank that has them, 1 for everyone.
function on.say(given)
	options(given, { words = 1, access = 1, run = 1 }, "on.say")
	local number = kinetix.keep(given.run)
	for _, word in each(given.words) do
		if not native.answer_word(word, number, whole(given.access, "access", 1, 6)) then
			fail("on.say: another script answers for '%s'", word)
		end
	end
end

for _, event in ipairs({ "login", "logout", "startup", "shutdown" }) do
	on[event] = function(run)
		if type(run) ~= "function" then
			fail("on.%s needs a function", event)
		end
		kinetix.listen(event, run)
	end
end

function on.every(seconds, run)
	kinetix.every(whole(seconds, "seconds", 1, 86400) * 1000, run)
end

function on.daily(hour, minute, run)
	kinetix.daily(whole(hour, "hour", 0, 23), whole(minute, "minute", 0, 59), 0, run)
end

--------------------------------------------------------------------- loading

-- What scripts of this server may use. They have no way to files or to the
-- system: a script is only about the game.
local environment = {
	on = on,
	world = world,
	after = kinetix.after,
	cancel = kinetix.cancel,
	log = {
		error = function(text) native.log("error", text) end,
		warn = function(text) native.log("warn", text) end,
		info = function(text) native.log("info", text) end,
	},
	kind = function(number, fact) return native.type(number, fact) end,
	time = os.time,
	date = os.date,
	assert = assert, error = error, ipairs = ipairs, next = next, pairs = pairs,
	pcall = pcall, select = select, tonumber = tonumber, tostring = tostring,
	type = type, unpack = unpack, math = math, string = string, table = table, bit = bit,
}
environment.__index = environment

function kinetix.compile(path, name)
	local source, reason = native.read(path)
	if not source then
		return nil, reason
	end
	local chunk
	chunk, reason = loadstring(source, "@" .. name)
	if chunk then
		chunks[name] = chunk
	end
	return chunk, reason
end

-- Runs a file and counts it. An error only leaves that file out.
function kinetix.run_file(chunk, reason, name, scope)
	report.files = report.files + 1
	local ok = chunk ~= nil
	if ok then
		if scope then
			setfenv(chunk, scope)
		end
		local before = current
		current = name
		native.next_script()
		ok, reason = try(chunk)
		current = before
	end
	if not ok then
		table.insert(report.broken, tostring(reason))
	end
	return ok
end

-- `lib` holds what scripts share; they ask for it with `include`.
function kinetix.load(folder)
	local shared = {}
	environment.include = function(name)
		if shared[name] == nil then
			local chunk, reason = kinetix.compile(folder .. "/lib/" .. name .. ".lua", "lib/" .. name .. ".lua")
			if not chunk then
				error(reason, 2)
			end
			setfenv(chunk, setmetatable({}, environment))
			shared[name] = chunk() or true
		end
		return shared[name]
	end
	for _, path in ipairs(native.files(folder .. "/scripts")) do
		local name = path:sub(#folder + 2)
		local chunk, reason = kinetix.compile(path, name)
		kinetix.run_file(chunk, reason, name, setmetatable({}, environment))
	end
end

-- For tests and tools.
function kinetix.run_source(name, source, for_canary)
	local chunk, reason = loadstring(source, "@" .. name)
	if not chunk then
		error(reason, 0)
	end
	if not for_canary then
		setfenv(chunk, setmetatable({}, environment))
	end
	chunk()
end

-- What names stand for things that do not exist yet; set by the bridge.
function kinetix.unknown()
	return nil
end

function kinetix.renamed() end

-- Ends loading: keeps scripts that need what does not exist from starting.
function kinetix.finish()
	local ready, waiting, needed = 0, {}, {}
	local handled = {}
	for _, handler in ipairs(handlers) do
		if handler.file then
			handled[handler.file .. ":" .. check.lines(handler.code)] = true
		end
	end
	local memory = {}
	for number, handler in ipairs(handlers) do
		if handler.file then
			local lacks = {}
			local chunk = chunks[handler.file]
			local function names_of(code)
				local names = check.names(code)
				if chunk then
					kinetix.renamed(names, check.outside(chunk))
				end
				return names
			end
			kinetix.unknown(names_of(handler.code), lacks)
			-- The functions of the file it may call, except other handlers.
			if chunk and check.has_upvalues(handler.code) then
				if not memory[handler.file] then
					local names = {}
					for lines, code in pairs(check.functions(chunk)) do
						if not handled[handler.file .. ":" .. lines] then
							kinetix.unknown(names_of(code), names)
						end
					end
					memory[handler.file] = names
				end
				for name in pairs(memory[handler.file]) do
					lacks[name] = true
				end
			end
			if next(lacks) then
				local list = {}
				for name in pairs(lacks) do
					needed[name] = (needed[name] or 0) + 1
					list[#list + 1] = name
				end
				table.sort(list)
				handler.waiting = true
				local reason = handler.file .. " needs " .. table.concat(list, ", ")
				waiting[#waiting + 1] = reason
				native.keep_waiting(number, reason)
			else
				ready = ready + 1
			end
		end
		handler.code = nil
	end
	chunks = {}
	for _, run in ipairs(kinetix.after_loading) do
		run()
	end
	local missing = {}
	for name, count in pairs(needed) do
		missing[#missing + 1] = { name, count }
	end
	table.sort(missing, function(one, other)
		if one[2] == other[2] then
			return one[1] < other[1]
		end
		return one[2] > other[2]
	end)
	return {
		files = report.files,
		broken = report.broken,
		ready = ready,
		waiting = waiting,
		missing = missing,
	}
end

kinetix.position = position
return kinetix
