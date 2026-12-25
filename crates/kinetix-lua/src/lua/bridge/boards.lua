-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What the scripts of the store, the daily reward, the calendar and the task
-- board need. Where Canary asks its database, this keeps values of its own.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

local boards = {}

---------------------------------------------------------------------- boosts

local function whole(number, most)
	return math.min(math.max(0, math.floor(tonumber(number) or 0)), most)
end

function Player:getXpBoostPercent()
	return (native.boosts(self))
end

function Player:getXpBoostTime()
	return (select(2, native.boosts(self)))
end

function Player:isXpBoostPaused()
	return (select(4, native.boosts(self)))
end

function Player:setXpBoostPercent(percent)
	native.set_store_boost(self, whole(percent, 65535), nil)
	return true
end

function Player:setXpBoostTime(seconds)
	native.set_store_boost(self, nil, whole(seconds, 65535))
	return true
end

function Player:setCalendarXpPercent(percent)
	native.set_calendar_boost(self, whole(percent, 65535))
	return true
end

function Tile:isRestingArea()
	return native.is_resting_area(classes.xyz(self:getPosition()))
end

---------------------------------------------------------------- daily reward

local SAVES, LAST_SAVE = "daily-reward.saves", "daily-reward.last-save"
local HISTORY, MOST_DAYS = "daily-reward.history", 15

-- When the last save should have been, whether the server was open or not.
local function last_save_time()
	local hour, minute = tostring(configManager.getString(configKeys.GLOBAL_SERVER_SAVE_TIME)):match("^(%d+):(%d+)")
	local now = os.time()
	local at = os.date("*t", now)
	at.hour, at.min, at.sec, at.isdst = tonumber(hour) or 6, tonumber(minute) or 0, 0, nil
	local when = os.time(at)
	if when > now then
		at.day = at.day - 1
		when = os.time(at)
	end
	return when
end

-- Opens the next day of rewards. A server that was closed for many days counts
-- one, so that nobody loses a streak for days it was not possible to claim.
local function open_day()
	local last = last_save_time()
	if (native.data(nil, LAST_SAVE) or 0) >= last then
		return false
	end
	native.set_data(nil, LAST_SAVE, last)
	native.set_data(nil, SAVES, (native.data(nil, SAVES) or 0) + 1)
	return true
end

local function daily_reward()
	local kept = DailyReward.storages
	classes.replace("GetDailyRewardServerSaveCount", function()
		return native.data(nil, SAVES) or 0
	end)
	classes.replace("RetrieveGlobalStorage", function(key)
		if key == kept.lastServerSave then
			return native.data(nil, LAST_SAVE) or 1
		end
		return native.data(nil, "global." .. key) or 1
	end)
	classes.replace("UpdateDailyRewardGlobalStorage", function(key, value)
		native.set_data(nil, key == kept.lastServerSave and LAST_SAVE or "global." .. key, value)
	end)
	classes.replace("UpdateDailyRewardServerSave", function()
		open_day()
		return true
	end)

	function DailyReward.insertHistory(guid, streak, description)
		local player = Player(guid)
		if not player then
			return false
		end
		local list = native.data(player, HISTORY) or {}
		table.insert(list, 1, { daystreak = streak, timestamp = os.time(), description = description })
		list[MOST_DAYS + 1] = nil
		return native.set_data(player, HISTORY, list)
	end

	function DailyReward.retrieveHistoryEntries(id)
		local player = Player(id)
		return player and (native.data(player, HISTORY) or {}) or false
	end
	classes.own(DailyReward.insertHistory)
	classes.own(DailyReward.retrieveHistoryEntries)
end

local function next_day()
	if not open_day() then
		return
	end
	for _, player in ipairs(Game.getPlayers()) do
		DailyReward.init(player:getId())
	end
end

------------------------------------------------------------------- the store

local PURCHASES, MOST_PURCHASES = "store.history", 40

-- Coins belong to the account, which is of the site: here nobody has any to
-- spend, and so nothing is sold for them.
local function no_coins()
	return 0
end
Player.getTibiaCoins, Player.getTransferableCoins, Player.getReservedCoins = no_coins, no_coins, no_coins

local touched = {}

-- Whether a window was used less than some milliseconds ago.
function Player:isUIExhausted(time)
	return native.now() - (touched[self:getId()] or -math.huge) < (time or 250)
end

function Player:updateUIExhausted()
	touched[self:getId()] = native.now()
end

-- Adds to what the store has given to a player.
function Player:createTransactionSummary(kind, amount, id)
	local name = ("store.summary.%d.%s"):format(kind, tostring(id or ""))
	return native.set_data(self, name, (native.data(self, name) or 0) + whole(amount, 65535))
end

-- Only its owner may put it up in a house.
function Item:setOwner(owner)
	local number = type(owner) == "number" and owner or native.creature(owner, "character")
	return native.set_attribute(self, "owner", number)
end

-- The changes to a container are always told together.
local BatchUpdate, batch_meta
BatchUpdate, batch_meta = classes.make("BatchUpdate", nil, function()
	return setmetatable({}, batch_meta)
end)
batch_meta.has_objects = true
function BatchUpdate:add()
	return true
end
function BatchUpdate:delete()
	return true
end

local function store()
	local shown
	-- History is written by account: that of who is buying is the one meant.
	local function owner(account)
		if shown and shown:getAccountId() == account then
			return shown
		end
		for _, player in ipairs(Game.getPlayers()) do
			if player:getAccountId() == account then
				return player
			end
		end
	end
	local function entries(account)
		local player = owner(account)
		return player and native.data(player, PURCHASES) or {}
	end

	function GameStore.insertHistory(account, mode, description, amount, coin)
		local player = owner(account)
		if not player then
			return false
		end
		local list = native.data(player, PURCHASES) or {}
		local id = (list[1] and list[1].id or 0) + 1
		table.insert(list, 1, {
			id = id, mode = mode, description = description, amount = amount, type = coin, time = os.time(),
		})
		list[MOST_PURCHASES + 1] = nil
		return native.set_data(player, PURCHASES, list)
	end
	function GameStore.retrieveHistoryTotalPages(account)
		return #entries(account)
	end
	function GameStore.retrieveHistoryEntries(account, page, size)
		local list, found = entries(account), {}
		local first = math.max(0, page - 1) * size
		for index = first + 1, math.min(#list, first + size) do
			found[#found + 1] = list[index]
		end
		return found
	end
	-- How much each product sells is not counted.
	function GameStore.getPopularityScore()
		return 0
	end
	for _, name in ipairs({ "insertHistory", "retrieveHistoryTotalPages", "retrieveHistoryEntries", "getPopularityScore" }) do
		classes.own(GameStore[name])
	end

	-- What could not be given is not paid for.
	function GameStore.processMountPurchase(player, id)
		if player:hasMount(id) then
			error({ code = 0, message = "You already own this mount." })
		elseif not player:addMount(id) then
			error({ code = 0, message = "This mount cannot be given to you. Your purchase has been cancelled." })
		end
	end
	classes.own(GameStore.processMountPurchase)

	local receive = GameStore.onRecvbyte
	if receive then
		function GameStore.onRecvbyte(player, ...)
			shown = player
			local answer = receive(player, ...)
			shown = nil
			return answer
		end
	end
end

--------------------------------------------------------------- the task board

local marks = {} -- icons over races, by player and race

function Player:setRaceIconOverlay(race, icon, enabled)
	if enabled == false then
		return false
	end
	local mine = marks[self:getId()] or {}
	marks[self:getId()] = mine
	mine[race] = mine[race] or {}
	for _, there in ipairs(mine[race]) do
		if there == icon then
			return false
		end
	end
	table.insert(mine[race], icon)
	return true
end

function Player:clearRaceIconOverlays(icon)
	local cleared = false
	for race, icons in pairs(marks[self:getId()] or {}) do
		for index = #icons, 1, -1 do
			if icon == nil or icons[index] == icon then
				table.remove(icons, index)
				cleared = true
			end
		end
	end
	return cleared
end

local TALISMAN_STEPS = { { 15, 50 }, { 40, 25 }, { math.huge, 10 } }

-- What a level of the talisman gives, in hundredths of a percent.
function boards.talisman(level)
	local given = 250
	for _, step in ipairs(TALISMAN_STEPS) do
		local levels = math.min(level, step[1])
		given, level = given + levels * step[2], level - levels
	end
	return given
end

-- What the task board makes of the monsters its player hunts.
local function hunted(player)
	local board, found = rawget(_G, "Taskboard"), {}
	local function about(race)
		found[race] = found[race] or { race = race, marks = {} }
		return found[race]
	end
	for race, icons in pairs(marks[player:getId()] or {}) do
		if icons[1] then
			about(race).marks = icons
		end
	end
	if not board or not board.isEnabled() or not board.isTaskboardEligible(player) then
		return found
	end
	local config, open = board.config, board.taskState
	local root = player:kv():scoped(config.stateScope)
	local bounty, weekly, upgrades = root:scoped("bounty"), root:scoped("weekly"), root:scoped("upgrades")
	local function level(name)
		return whole(upgrades:get(name), config.upgrades.maxLevel)
	end
	local talisman = {
		item = config.talisman.itemId,
		damage = boards.talisman(level("damage")), damage_chance = config.talisman.damageActivationChance,
		leech = boards.talisman(level("life-leech")), leech_chance = config.talisman.lifeLeechActivationChance,
	}
	local function hunt(task)
		local race = task:get("race-id")
		if race and task:get("state") ~= open.completed and (task:get("current") or 0) < (task:get("required") or 0) then
			about(race).talisman = talisman
		end
	end
	local task = bounty:scoped("task-0")
	if (bounty:get("task-count") or 0) > 0 and task:get("state") == open.selected then
		hunt(task)
		if task:get("elite") == true and task:get("race-id") then
			about(task:get("race-id")).elite = {
				hits_harder = config.elite.monsterDamagePercent, hurts_less = config.elite.playerDamageReductionPercent,
			}
		end
	end
	if root:scoped("general"):get("weekly-talisman-upgrade") == true and weekly:get("selection-pending") == false then
		for index = 0, (weekly:get("kill-count") or 0) - 1 do
			hunt(weekly:scoped("kill-" .. index))
		end
	end
	return found
end

-- What the soulpit may ask for.
function Game.getSoulCoreItems()
	local list = {}
	for index, id in ipairs(native.types_ending(" soul core")) do
		list[index] = ItemType(id)
	end
	return list
end

-- The client is told of it with its own message.
function Player:setDailyReward()
	return true
end

local waiting = {}

-- Tells the engine what a player hunts, once for all that changes together.
local function review(player)
	local id = player:getId()
	if waiting[id] then
		return
	end
	waiting[id] = true
	kinetix.after(1, function()
		waiting[id] = nil
		local there = Player(id)
		if there then
			local list = {}
			for _, about in pairs(hunted(there)) do
				list[#list + 1] = about
			end
			table.sort(list, function(one, other) return one.race < other.race end)
			native.set_quarries(there, list)
		end
	end)
end

Player.refreshVisibleCreatureIcons = review

-- Whenever a script keeps something of a player.
function parts.on_kept(owner, name)
	if owner and name:sub(1, 11) == "task-board." then
		review(owner)
	end
end

-- The board adds to its totals in the characters of Canary, and a boss leaves
-- there the best somebody did. Here they are kept with the player.
local ADDS = "^UPDATE `players` SET `([%w_]+)` = `%1` %+ (%d+) WHERE `id` = (%d+)$"
local RAISES = "^UPDATE `players` SET `([%w_]+)` = GREATEST%(`%1`, (%d+)%) WHERE `id` = (%d+)$"

function db.asyncQuery(text)
	text = tostring(text)
	local column, amount, guid = text:match(ADDS)
	local adds = column ~= nil
	if not adds then
		column, amount, guid = text:match(RAISES)
	end
	local player = column and Player(tonumber(guid))
	if not player then
		local kept = parts.records.keep_score(text)
		if kept ~= nil then
			return kept
		end
		error("db.asyncQuery does not exist in Kinetix yet", 2)
	end
	local name = "totals." .. column
	local before = native.data(player, name) or 0
	amount = tonumber(amount)
	return native.set_data(player, name, adds and before + amount or math.max(before, amount))
end

------------------------------------------------------------------- the client

-- Nothing here talks to a client apart from what the official one knows.
local function official_only()
	function Player.sendExtendedOpcode()
		return false
	end
	function Player.isUsingOTCR()
		return false
	end
	classes.own(Player.sendExtendedOpcode)
	classes.own(Player.isUsingOTCR)
end

function boards.after_library()
	official_only()
end

function boards.after_modules()
	if rawget(_G, "DailyReward") then
		daily_reward()
		local save = tostring(configManager.getString(configKeys.GLOBAL_SERVER_SAVE_TIME))
		local hour, minute = save:match("^(%d+):(%d+)")
		kinetix.daily(tonumber(hour) or 6, tonumber(minute) or 0, 0, next_day)
		kinetix.listen("startup", open_day, function() end)
	end
	-- For clients that take more than the official one does.
	if rawget(_G, "Taskboard") then
		Taskboard.wire.sendCreatureLists = function() end
		classes.own(Taskboard.wire.sendCreatureLists)
	end
	if rawget(_G, "GameStore") then
		store()
	end
end

-- What login.lua of Canary does about them.
function boards.arrive(player)
	local calendar = rawget(_G, "AnniversaryCalendar")
	if calendar and calendar.getXpPercent then
		player:setCalendarXpPercent(calendar.getXpPercent(player))
	end
	if rawget(_G, "DailyReward") then
		DailyReward.init(player:getId())
	end
	review(player)
end

kinetix.listen("logout", function(who)
	local id = native.creature(who, "number")
	marks[id], touched[id] = nil, nil
end, function() end)

return boards
