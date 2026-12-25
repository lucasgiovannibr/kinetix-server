-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Finds out what a function needs before it runs, from the names in its
-- compiled code. A script that stops halfway may already have taken an item or
-- marked a quest as done, so it is better not to start it.
local util = require("jit.util")

local check = {}

-- Names used by a function and by those written inside it.
local function collect(code, names, inner)
	local index = -1
	while true do
		local constant = util.funck(code, index)
		if constant == nil then
			return names
		end
		local kind = type(constant)
		if kind == "string" then
			names[constant] = true
		elseif kind == "proto" then
			if inner then
				inner(constant)
			end
			collect(constant, names, inner)
		end
		index = index - 1
	end
end

function check.names(code)
	return collect(code, {})
end

-- The names a file uses outside its functions.
function check.outside(chunk)
	local names, index = {}, -1
	while true do
		local constant = util.funck(chunk, index)
		if constant == nil then
			return names
		elseif type(constant) == "string" then
			names[constant] = true
		end
		index = index - 1
	end
end

local function lines(code)
	local info = util.funcinfo(code)
	return info.linedefined .. "-" .. info.lastlinedefined
end

-- Tells functions of the same file apart.
check.lines = lines

-- The functions a file defines, by their lines.
function check.functions(chunk)
	local found = {}
	collect(chunk, {}, function(code)
		found[lines(code)] = code
	end)
	return found
end

-- Names of the local functions and values of its file that a function uses.
function check.has_upvalues(code)
	return util.funcinfo(code).upvalues > 0
end

return check
