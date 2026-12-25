-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What `login.lua` of Canary does and the arrival of this server does not: it
-- starts the scripts that follow every player. The other half of that file is
-- in `data/scripts/players/arrival.lua`, or done by the engine.
local kinetix, parts = ...

-- Not here: DropLoot, as the engine takes what a dead player loses. Those that
-- need what does not exist yet are not started by `registerEvent`.
local FOLLOWERS = {
	"PlayerDeath", "BossParticipation", "UpdatePlayerOnAdvancedLevel", "ContainerSort", "ShieldSlamWeaken",
	"SpellAim", "StanceDodge", "StanceLogout", "StoreHistoryDetails", "TaskboardElite",
}

-- Calls a method of the libraries of Canary, if it was loaded.
local function call(player, name, ...)
	local method = Player[name]
	return method and method(player, ...)
end

local function later(delay, player, name, ...)
	kinetix.after(delay, function(id, ...)
		local there = Player(id)
		return there and call(there, name, ...)
	end, player:getId(), ...)
end

local function arrive(player)
	player = parts.classes.old(player)
	for _, name in ipairs(FOLLOWERS) do
		player:registerEvent(name)
	end
	if StanceGroup and StanceGroup.restore then
		StanceGroup.restore(player)
	end
	parts.boards.arrive(player)
	parts.records.arrive(player)
	parts.hazard.arrive(player)
	parts.soulpit.arrive(player)
	local tracker = QuestTrackerServerConfig
	if tracker then
		-- The client tells what it tracks as it enters, before the server did.
		call(player, "beginQuestTrackerInitialSync")
		call(player, "loadTrackedMissions", false)
		later(tracker.loginLoadDelay, player, "loadTrackedMissions")
		later(tracker.loginLoadDelay, player, "updateQuestTrackerKnownQuests", false)
		later(tracker.initialSyncWindow, player, "finishQuestTrackerInitialSync")
	end
end

function parts.follow_arrivals()
	kinetix.listen("login", arrive)
end
