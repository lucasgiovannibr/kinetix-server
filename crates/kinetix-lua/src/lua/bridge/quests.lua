-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- The library of Canary goes through every quest and mission of the game,
-- several times, whenever a storage of a player changes. Here it only meets
-- the few that have to do with that storage.
local _, parts = ...

local quests = {}

local by_storage -- by the number of a storage, the quests that use it

local function build()
	by_storage = {}
	local everything = { __index = Quests }
	for number, quest in pairs(Quests) do
		local function note(key)
			key = tonumber(key)
			if key then
				by_storage[key] = by_storage[key] or setmetatable({}, everything)
				by_storage[key][number] = quest
			end
		end
		note(quest.startStorageId)
		note(quest.endStorageId)
		for _, mission in ipairs(quest.missions or {}) do
			note(mission.storageId)
		end
	end
end

-- Runs a function that looks for the quests of a storage with only those to
-- look through. By its number it still finds any other.
local function among_few(run, key_at)
	return function(...)
		if not by_storage then
			build()
		end
		local few = by_storage[tonumber((select(key_at, ...)))]
		if not few then
			return false
		end
		local all = Quests
		Quests = few
		local function back(ok, ...)
			Quests = all
			if not ok then
				error((...), 0)
			end
			return ...
		end
		return back(pcall(run, ...))
	end
end

function quests.after_library()
	if type(rawget(_G, "Quests")) ~= "table" then
		return
	end
	local classes = parts.classes
	local function narrow(class, name, key_at)
		if class[name] then
			class[name] = among_few(class[name], key_at)
			classes.own(class[name])
		end
	end
	narrow(Game, "isQuestStorage", 1)
	narrow(Game, "isQuestStorageKey", 1)
	narrow(Player, "autoTrackStartedQuestByStorage", 2)
	narrow(Player, "sendQuestBanners", 2)
	local add = Game.addQuest
	Game.addQuest = function(...)
		by_storage = nil
		return add(...)
	end
	classes.own(Game.addQuest)
end

return quests
