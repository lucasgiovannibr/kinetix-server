-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- The classes Canary's scripts know. What this server does not have yet is
-- told apart from what does not exist: using it is an error with its name.
local kinetix, parts = ...
local native = kinetix.native

local classes = { loading = true, metas = {}, unused = {} }
local raw_getmetatable = getmetatable

for name, value in pairs(parts.constants) do
	_G[name] = value
end

-- Names Canary has, by class.
local known = {}
for class, list in pairs(parts.names) do
	known[class] = {}
	for name in list:gmatch("%S+") do
		known[class][name] = true
	end
end
classes.known = known

-- Stands for what does not exist yet while files are being loaded: accepts
-- anything and does nothing, so that a file can register what does exist. It
-- is never given to a script that is running.
local inert = newproxy(true)
do
	local meta = raw_getmetatable(inert)
	local function nothing()
		return inert
	end
	meta.__index = nothing
	meta.__newindex = function() end
	meta.__call = nothing
	meta.__concat = function() return "" end
	meta.__tostring = function() return "" end
	meta.__len = function() return 0 end
	for _, name in ipairs({ "add", "sub", "mul", "div", "mod", "unm", "pow" }) do
		meta["__" .. name] = function() return 0 end
	end
	meta.__lt = function() return false end
	meta.__le = function() return false end
end

-- What asking the database answers during loading: nothing found.
local answers = { ["db.storeQuery"] = false, ["db.query"] = false, ["db.tableExists"] = false }

-- A function that does not exist yet.
function classes.lacking(name)
	return function()
		if classes.loading then
			classes.unused[name] = (classes.unused[name] or 0) + 1
			if answers[name] ~= nil then
				return answers[name]
			end
			return inert
		end
		error(name .. " does not exist in Kinetix yet", 2)
	end
end

local lacking = {}
local function lack(class, name)
	local full = class .. "." .. name
	lacking[full] = lacking[full] or classes.lacking(full)
	return lacking[full]
end

-- Makes a class. `create` makes an object of it from the arguments given to
-- its name.
function classes.make(name, parent, create)
	local methods = {}
	local above = parent and _G[parent]
	local meta = { __index = methods, __metatable = methods }
	classes.metas[name] = meta
	setmetatable(methods, {
		__index = function(_, key)
			if above then
				local value = above[key]
				if value ~= nil then
					return value
				end
			end
			if known[name] and known[name][key] then
				return lack(name, key)
			end
		end,
		__call = function(_, ...)
			return (create or lack(name, "new"))(...)
		end,
	})
	_G[name] = methods
	return methods, meta
end

-- Classes with nothing in them yet, all as Canary names them.
for name in pairs(known) do
	if name ~= "_G" then
		classes.make(name)
	end
end

for name in pairs(known._G) do
	_G[name] = lack("_G", name)
end

function rawgetmetatable(name)
	return classes.metas[name]
end

-- Objects of the engine answer with the methods of their class.
function getmetatable(value)
	local class = native.class_of(value)
	if class then
		return _G[classes.of_number[class]]
	end
	return raw_getmetatable(value)
end

-- Classes whose objects the engine makes, by their number there.
classes.of_number = { [2] = "Player", [3] = "Item", [4] = "Container", [5] = "Teleport", [6] = "Monster", [7] = "Npc" }

function classes.bind(number)
	local meta = classes.metas[classes.of_number[number]]
	local is_creature = number ~= 3 and number ~= 4 and number ~= 5
	native.set_finder(number, function(self, key)
		if key == "uid" and is_creature then
			return native.creature(self, "number")
		end
		local index = meta.__index
		if type(index) == "function" then
			return index(self, key)
		end
		return index[key]
	end)
end

local numbers = { player = 2, monster = 6, npc = 7 }

-- Turns what the engine gives into what these scripts expect.
function classes.old(value)
	if value == nil or value == false then
		return nil
	end
	local class = native.class_of(value)
	if class == 0 then
		-- Nothing for who is already gone.
		local kind = native.creature(value, "kind")
		return kind and native.as_class(value, numbers[kind]) or nil
	elseif class ~= 1 then
		return value
	end
	local kind = native.item(value, "type")
	if not kind then
		return nil
	elseif native.item(value, "contains") then
		return native.as_class(value, 4)
	elseif native.type(kind, "role") == "teleport" then
		return native.as_class(value, 5)
	end
	return native.as_class(value, 3)
end

function classes.is_creature(value)
	local class = native.class_of(value)
	return class == 0 or class == 2 or class == 6 or class == 7
end

function classes.all(list)
	for index, value in ipairs(list) do
		list[index] = classes.old(value)
	end
	return list
end

-- Coordinates of a position given by a script.
function classes.xyz(position)
	if type(position) ~= "table" or not position.x then
		error("a position is expected", 3)
	end
	return position.x, position.y, position.z
end

-- Item type from a number or a name; nothing if it does not exist.
function classes.type_of(value)
	if type(value) == "string" then
		return native.type_named(value)
	elseif type(value) == "number" and value >= 0 and value <= 65535 and native.type(value, "exists") then
		return value
	end
end

-- Codes for the reasons the engine gives in words.
local codes = {}
for code, text in pairs(parts.messages) do
	if not codes[text] or code < codes[text] then
		codes[text] = code
	end
end
codes["You cannot put more objects in this container."] = RETURNVALUE_CONTAINERNOTENOUGHROOM

function classes.code(ok, reason)
	if ok then
		return RETURNVALUE_NOERROR
	end
	return codes[reason] or RETURNVALUE_NOTPOSSIBLE
end

------------------------------------------------------- what does not exist yet

-- Classes of things that are in the game while it runs. Names from the others
-- are too common to be recognized: there the class itself is what is missing.
local running = {
	"Player", "Creature", "Monster", "MonsterType", "Npc", "Item", "Container", "Teleport",
	"Tile", "Position", "ItemType", "Game", "Vocation", "Group", "Guild", "House", "Party", "db", "_G",
}
-- Functions of this bridge need no looking into.
local own = {}
local written -- functions in Lua, by name
local absent -- names that would fail
local lesser -- names that would fail in some classes only, by class
local modules -- tables of functions that scripts share, by name
local standard = { _G = true, string = true, table = true, math = true, os = true, io = true, bit = true, package = true, debug = true, coroutine = true, jit = true }

function classes.close()
	for name in pairs(known) do
		local methods = name == "_G" and _G or _G[name]
		if type(methods) == "table" then
			for key, value in pairs(methods) do
				if type(value) == "function" then
					own[value] = true
				end
			end
		end
	end
end

-- Tells that a function belongs to this bridge.
function classes.own(run)
	own[run] = true
end

-- Puts a function in the place of one from the library of Canary.
function classes.replace(name, run)
	_G[name] = run
	own[run] = true
end

local function survey()
	written, absent, modules, lesser = {}, {}, {}, {}
	local function note(name, value)
		if type(value) == "function" and not own[value] and pcall(kinetix.check.lines, value) then
			written[name] = written[name] or {}
			table.insert(written[name], value)
		end
	end
	for name, value in pairs(_G) do
		if type(name) == "string" then
			note(name, value)
			if type(value) == "table" and not known[name] and not standard[name] then
				modules[name] = value
			end
		end
	end
	local present = {}
	for _, class in ipairs(running) do
		local methods = class == "_G" and _G or _G[class]
		for name, value in pairs(methods) do
			if class ~= "_G" then
				note(name, value)
				present[name] = true
			elseif not lacking["_G." .. tostring(name)] or value ~= lacking["_G." .. name] then
				present[name] = true
			end
		end
	end
	for _, class in ipairs(running) do
		for name in pairs(known[class] or {}) do
			-- Another class has it; the script probably means this one if it
			-- names it too, as in `ItemType(id):getAttack()`.
			if class ~= "_G" and present[name] and _G[class][name] == lacking[class .. "." .. name] then
				lesser[class] = lesser[class] or {}
				lesser[class][name] = class .. ":" .. name
			end
			-- Texts have some of these names too, such as `split`; which one is
			-- meant is only known when it runs.
			-- What a kind answers to is written there, not called.
			local answers = class == "MonsterType" and name:match("^on%u") or name == "outfit"
			if not present[name] and not string[name] and not answers then
				absent[name] = class == "_G" and name or class .. ":" .. name
			end
		end
	end
	for class in pairs(known) do
		-- Of the database, some uses are answered here.
		if class ~= "_G" and class ~= "db" and not classes.metas[class].has_objects then
			absent[class] = class
		end
	end
end

local needs = {}

-- Adds to `lacks` what a function with these names would not find.
local function unknown(names, lacks)
	if not written then
		survey()
	end
	local function follow(code, module)
		if not needs[code] then
			needs[code] = {}
			local used = kinetix.check.names(code)
			-- Its file may call the module by a shorter name.
			if module then
				used[module] = true
			end
			unknown(used, needs[code])
		end
		for name in pairs(needs[code]) do
			lacks[name] = true
		end
	end
	for name in pairs(names) do
		if absent[name] then
			lacks[absent[name]] = true
		end
		for _, code in ipairs(written[name] or {}) do
			follow(code)
		end
		for member, full in pairs(lesser[name] or {}) do
			if names[member] and not written[member] then
				lacks[full] = true
			end
		end
		if modules[name] then
			for member in pairs(names) do
				local value = rawget(modules[name], member)
				if type(value) == "function" and not own[value] and pcall(kinetix.check.lines, value) then
					follow(value, name)
				end
			end
		end
	end
end
kinetix.unknown = unknown

-- Adds the modules a file names outside its functions, as in
-- `local TD = Tibiadrome`: its functions may use the other name.
function kinetix.renamed(names, outside)
	if not written then
		survey()
	end
	for name in pairs(outside) do
		if modules[name] then
			names[name] = true
		end
	end
end

return classes
