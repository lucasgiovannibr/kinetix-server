-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Loads the folders of Canary in the order it does.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

-- The part of `debug` that scripts use to name the file they are in.
debug = {
	getinfo = function()
		return { source = "@" .. (kinetix.file() or "?"), short_src = kinetix.file() or "?", currentline = 0 }
	end,
	traceback = function(text)
		return tostring(text or "")
	end,
	sethook = function() end,
}

local function read_settings(folder)
	for _, name in ipairs({ "config.lua", "config.lua.dist" }) do
		local source = native.read(folder .. "/" .. name)
		local chunk = source and loadstring(source, "@" .. name)
		if chunk then
			local values = {}
			setfenv(chunk, setmetatable(values, { __index = { os = os, math = math, string = string } }))
			chunk()
			-- Only what scripts may know: passwords are not among the settings.
			for _, setting in pairs(parts.settings) do
				parts.config[setting[1]] = rawget(values, setting[1])
			end
			return
		end
	end
	error("there is no config.lua in " .. folder, 0)
end

-- What the library of Canary does in a way that has no place here.
local function replace()
	-- Corrects keys that its old versions saved in its own database.
	classes.replace("updateKeysStorage", function() end)
	parts.zone_rules()
	-- The engine knows what each vocation gets back from food.
	Player.feed = function(player, seconds)
		return native.feed(player, seconds)
	end
	classes.own(Player.feed)
	parts.storages.after_library()
	parts.quests.after_library()
	parts.boards.after_library()
	parts.bosses.after_library()
	parts.records.after_library()
	parts.hazard.after_library()
	parts.soulpit.after_library()
	parts.taints.after_library()
	parts.hirelings.after_library()
end

return function(folder, has_festivals)
	read_settings(folder)
	parts.folder = folder
	local core = folder .. "/" .. configManager.getString("CORE_DIRECTORY")
	local pack = folder .. "/" .. configManager.getString("DATA_DIRECTORY")

	-- Scripts read what is in the folder and leave it as it is. They have no
	-- way to run programs.
	local open = io.open
	io = {
		close = function(file)
			return file and file:close()
		end,
		open = function(path, mode)
			if mode and mode:find("[wa+]") then
				return nil, "scripts do not write files"
			end
			if not path:match("^%a:") and path:sub(1, 1) ~= "/" then
				path = folder .. "/" .. path
			end
			local place = path:gsub("\\", "/")
			local inside = place:sub(1, #folder + 1):lower() == folder:lower() .. "/"
			-- The settings have the password of the database.
			if not inside or place:find("..", 1, true) or place:lower():find("config.lua", 1, true) then
				return nil, "scripts read only what is in their folder"
			end
			return open(path, mode)
		end,
	}
	os = { time = os.time, date = os.date, clock = os.clock, difftime = os.difftime }
	-- `require` would give the ones that were there before.
	package.loaded.io, package.loaded.os = io, os
	-- What was compiled elsewhere is not checked by anyone.
	local read_text = loadstring
	local function text_only(source, name)
		if type(source) ~= "string" or source:sub(1, 1) == "\27" then
			return nil, "only the text of a script can be loaded"
		end
		return read_text(source, name)
	end
	loadstring = text_only
	load = function(source, name, _, scope)
		if type(source) == "function" then
			local pieces = {}
			for piece in source do
				if piece == "" then
					break
				end
				pieces[#pieces + 1] = piece
			end
			source = table.concat(pieces)
		end
		local chunk, reason = text_only(source, name)
		return chunk and scope and setfenv(chunk, scope) or chunk, reason
	end

	local function short(path)
		return path:sub(1, #folder + 1) == folder .. "/" and path:sub(#folder + 2) or path
	end

	local function compile(path)
		if not path:match("^%a:") and path:sub(1, 1) ~= "/" then
			path = folder .. "/" .. path
		end
		return kinetix.compile(path, short(path))
	end

	loadfile = compile

	function dofile(path)
		local chunk, reason = compile(path)
		if not chunk then
			error(reason, 0)
		end
		return chunk()
	end

	local function run(path)
		local chunk, reason = compile(path)
		kinetix.run_file(chunk, reason, short(path))
	end

	-- Brings the database of Canary up to date; this server has its own.
	local skipped = { ["register_migrations.lua"] = true, game_migrations = true }
	-- Done by this server in another place.
	local replaced = {
		["creaturescripts/player/login.lua"] = true,
		-- The world knows the costs of the forge and shares the dust itself.
		["systems/item_tiers.lua"] = true,
		["creaturescripts/monster/forge_kill.lua"] = true,
		-- The engine keeps the deaths, the wars, the prizes of bosses and what
		-- friends allow each other.
		["creaturescripts/player/death.lua"] = true,
		["creaturescripts/player/guild_motd.lua"] = true,
		["globalevents/update_guild_war_status.lua"] = true,
		["systems/reward_chest.lua"] = true,
		["eventcallbacks/player/on_login_complete_friends.lua"] = true,
		-- These put the database of Canary in order.
		["globalevents/server_initialization.lua"] = true,
		["globalevents/update.lua"] = true,
		-- In `hazard.lua`. The bonus of loot is no longer in the game.
		["systems/hazard_primal.lua"] = true,
		["quests/the_primal_ordeal/creaturescripts_the_primal_menace_killed.lua"] = true,
		["eventcallbacks/monster/ondroploot_hazard.lua"] = true,
		["eventcallbacks/party/on_disband.lua"] = true,
		-- In `soulpit.lua`.
		["quests/soulpit/exalted_core.lua"] = true,
		["quests/soulpit/ondroploot_soul_core.lua"] = true,
		["quests/soulpit/soul_prism.lua"] = true,
		["quests/soulpit/soulpit_creatureevents.lua"] = true,
		["quests/soulpit/soulpit_fight.lua"] = true,
		["quests/soulpit/soulpit_intensehex.lua"] = true,
		["quests/soulpit/soulpit_opressor.lua"] = true,
		-- In `echoes.lua`.
		["globalevents/echo_raids.lua"] = true,
		["talkactions/god/echo_raid.lua"] = true,
		-- In `hirelings.lua`.
		["npc/hireling.lua"] = true,
		["actions/items/hireling_lamp.lua"] = true,
		["globalevents/hireling_save.lua"] = true,
		-- Premium time and coins are bought with coins, which are of the
		-- website: no item gives them.
		["actions/items/premium_scroll.lua"] = true,
		["actions/items/store_coins.lua"] = true,
		-- The engine has the welcome back gift.
		["creaturescripts/others/returner.lua"] = true,
		-- Not in the official game.
		["talkactions/player/livestream_system.lua"] = true,
		-- In `records.lua`.
		["actions/other/outfit_memorial.lua"] = true,
	}

	local function run_folder(path, is_library)
		for _, file in ipairs(native.files(path)) do
			local parent, name = file:match("([^/]+)/([^/]+)$")
			local other = not is_library and (parent == "lib" or parent == "events")
			local ours = skipped[name] or skipped[parent] or replaced[file:match("scripts/(.*)$") or file:match("npc/.*$")]
			if name:sub(1, 1) ~= "#" and not ours and not other then
				run(file)
			end
		end
	end

	package.path = folder .. "/?.lua;" .. core .. "/?.lua;" .. pack .. "/?.lua"

	classes.close()
	run(core .. "/core.lua")
	replace()
	run(core .. "/npclib/load.lua")
	parts.npcs.keep_library()
	parts.guild_bank.after_library()
	run_folder(core .. "/scripts/lib", true)
	run_folder(core .. "/scripts")
	parts.load_modules(core .. "/modules", run)
	parts.boards.after_modules()
	run_folder(pack .. "/scripts/lib", true)
	run_folder(pack .. "/scripts")
	parts.monsters.take_over()
	run_folder(pack .. "/monster")
	parts.npcs.take_over()
	run_folder(pack .. "/npc")
	parts.records.after_scripts()
	parts.soulpit.after_scripts()
	parts.echoes.after_scripts()
	parts.hirelings.after_scripts()
	parts.follow_arrivals()
	if has_festivals then
		parts.festivals.open(core, run)
	end
	table.insert(kinetix.after_loading, parts.monsters.finish)
	table.insert(kinetix.after_loading, parts.npcs.finish)
	table.insert(kinetix.after_loading, parts.finish_weapons)
	classes.loading = false
end
