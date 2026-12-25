-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What scripts of Canary wrote in its database and read back while the game
-- waited. Here it is kept with the values of the world and of each player,
-- which are saved along with everything else.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

local records = {}

local function each(prefix, run)
	for _, name in ipairs(native.data_names(nil, prefix)) do
		run(native.data(nil, name), name:sub(#prefix + 1), name)
	end
end

------------------------------------------------------------- the Tibiadrome

-- One record for each player in a rotation, and one for each prize to come.
local SCORES, PRIZES = "tibiadrome.scores.%d.", "tibiadrome.prizes.%d."
-- The last rotation a player got the prize of. It is saved with the prize
-- itself, so that no one gets it twice, nor loses it.
local TAKEN = "tibiadrome.taken"
local SCORED = "^INSERT INTO `tibiadrome_scores` .- VALUES %((%d+), (%d+), (%d+), (%d+), (%d+)%) ON DUPLICATE KEY UPDATE "

-- Answers a script that tells its database about a score.
function records.keep_score(text)
	local guid, rota, level, experience, at = text:match(SCORED)
	local player = guid and Player(tonumber(guid))
	if not player then
		return nil
	end
	return native.set_data(nil, SCORES:format(rota) .. guid, {
		name = player:getName(), level = tonumber(level), experience = tonumber(experience), at = tonumber(at),
	})
end

-- The best of a rotation first. With the same level, whoever had less
-- experience; with the same of both, whoever got there before.
local function scores_of(rota)
	local list = {}
	each(SCORES:format(rota), function(score, guid)
		if score.level > 0 then
			score.id = tonumber(guid)
			list[#list + 1] = score
		end
	end)
	table.sort(list, function(one, other)
		if one.level ~= other.level then
			return one.level > other.level
		elseif one.experience ~= other.experience then
			return one.experience < other.experience
		elseif one.at ~= other.at then
			return one.at < other.at
		end
		return one.id < other.id
	end)
	return list
end

local function tibiadrome(TD)
	function TD.topOfRota(rota, limit)
		local list = {}
		for index, score in ipairs(scores_of(rota)) do
			if index > limit then
				break
			end
			list[index] = { name = score.name, level = score.level }
		end
		return list
	end

	local function give(player, rota, prize)
		native.set_data(player, TAKEN, rota)
		TD.addPoints(player, prize.points)
		local kinds, given = {}, 0
		for _, id in pairs(rawget(_G, "Concoction") and Concoction.Ids or {}) do
			kinds[#kinds + 1] = id or nil
		end
		local inbox = player:getStoreInbox()
		for _ = 1, #kinds > 0 and inbox and prize.potions or 0 do
			given = given + (inbox:addItem(kinds[math.random(#kinds)], 1) and 1 or 0)
		end
		if prize.champion then
			player:kv():scoped(TD.STORAGE_SCOPE):set("champion-until", TD.rotaEnd(rota + 1))
			player:addTitle(TD.TITLE_CHAMPION)
		end
		local text = ("Tibiadrome rotation #%d is over. You ranked %d and received %d drome points"):format(rota, prize.rank, prize.points)
		if given > 0 then
			text = text .. (" and %d potion(s) in your store inbox"):format(given)
		end
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, text .. (prize.champion and ", and the title Reigning Drome Champion." or "."))
	end

	function TD.claimRewards(player)
		local waiting = {}
		each(PRIZES:format(player:getGuid()), function(prize, rota, name)
			waiting[#waiting + 1] = { prize = prize, rota = tonumber(rota), name = name }
		end)
		table.sort(waiting, function(one, other) return one.rota < other.rota end)
		for _, it in ipairs(waiting) do
			if it.rota > (native.data(player, TAKEN) or 0) then
				give(player, it.rota, it.prize)
			else
				-- Taken before, and saved as such.
				native.set_data(nil, it.name, nil)
			end
		end
	end

	function TD.closeRota(rota)
		local rows = {}
		for index, score in ipairs(scores_of(rota)) do
			rows[index] = { id = score.id, level = score.level, exp = score.experience }
		end
		local prizes = TD.computeRewards(rows)
		for _, prize in ipairs(prizes) do
			native.set_data(nil, PRIZES:format(prize.id) .. rota, {
				rank = prize.rank, points = prize.points, potions = prize.potions, champion = prize.champion == true,
			})
		end
		-- The one before this is not shown anywhere any more.
		each("tibiadrome.scores.", function(_, rest, name)
			if tonumber(rest:match("^%d+")) < rota then
				native.set_data(nil, name, nil)
			end
		end)
		kv.scoped(TD.STORAGE_SCOPE):set("processed-rota", rota)
		native.log("info", ("Tibiadrome rotation %d is over, with %d in it"):format(rota, #prizes))
		for _, player in ipairs(Game.getPlayers()) do
			TD.claimRewards(player)
			TD.syncPlayer(player)
		end
	end

	for _, name in ipairs({ "topOfRota", "claimRewards", "closeRota" }) do
		classes.own(TD[name])
	end
end

--------------------------------------------- what others may ask of a player

-- Values that are asked even when the player is away: called with the player
-- and the new value as it changes, and again whenever the player arrives.
local noted = {}

function records.note(player, key, value)
	if noted[key] then
		noted[key](player, value)
	end
end

function records.arrive(player)
	for key, note in pairs(noted) do
		local value = player:getStorageValue(key)
		if value ~= -1 then
			note(player, value)
		end
	end
end

-- The highest value among the characters of an account.
local function of_account(player, key)
	return ("account.%d.storage.%d"):format(player:getAccountId(), key)
end

local function follow_account(key)
	noted[key] = function(player, value)
		local name = of_account(player, key)
		if value > (native.data(nil, name) or -1) then
			native.set_data(nil, name, value)
		end
	end
end

local function account_storage()
	-- Who has been in Dawnport may be told about Rookgaard.
	follow_account(Storage.Dawnport.Mainland)
	Player.getAccountStorage = function(player, key)
		if not noted[key] then
			error("Player.getAccountStorage of " .. tostring(key) .. " does not exist in Kinetix yet", 2)
		end
		return native.data(nil, of_account(player, key)) or false
	end
	classes.own(Player.getAccountStorage)
end

---------------------------------------------------- the memorial of outfits

local MEMORIAL = "memorial.%d."
local MEMORIAL_ITEMS = { 31518, 31519, 31520, 31521, 31522, 31523 }

local function follow_memorial(key)
	noted[key] = function(player, value)
		local known = value >= 1 and value <= 3
		native.set_data(nil, MEMORIAL:format(key) .. player:getGuid(), known and { name = player:getName(), part = value } or nil)
	end
end

-- Names of who has each part of an outfit: armor, helmet and boots.
local function write_owners(message, key)
	local owners = { {}, {}, {} }
	each(MEMORIAL:format(key), function(owner)
		table.insert(owners[owner.part], owner.name)
	end)
	for _, names in ipairs(owners) do
		table.sort(names)
		message:addU16(#names)
		for _, name in ipairs(names) do
			message:addString(name)
		end
	end
end

local function memorial()
	local golden, royal = Storage.Quest.U12_15.GoldenOutfits, Storage.OutfitQuest.RoyalCostumeOutfit
	follow_memorial(golden)
	follow_memorial(royal)
	local action = Action()
	function action.onUse(player)
		local message = NetworkMessage()
		message:addByte(0xB0)
		-- What each part costs, with those before it.
		for _, gold in ipairs({ 500000000, 750000000, 1000000000 }) do
			message:addU32(gold)
		end
		write_owners(message, golden)
		for _ = 1, 3 do
			message:addU16(30000) -- silver tokens
			message:addU16(25000) -- gold tokens
		end
		write_owners(message, royal)
		message:sendToPlayer(player)
		return true
	end
	action:id(unpack(MEMORIAL_ITEMS))
	action:register()
end

------------------------------------------------------------------ weddings

local WEDDING = "wedding.%d"

local function wedding(guid)
	return native.data(nil, WEDDING:format(tonumber(guid) or 0)) or {}
end

local function set_wedding(guid, field, value)
	local record, player = wedding(guid), Player(tonumber(guid))
	record[field] = value
	record.name = player and player:getName() or record.name
	-- Nothing is left to be known of who is free again.
	local is_free = (record.status or 0) == 0 and (record.spouse or -1) == -1
	native.set_data(nil, WEDDING:format(guid), not is_free and record or nil)
end

local function weddings()
	classes.replace("getPlayerMarriageStatus", function(guid) return wedding(guid).status or 0 end)
	classes.replace("getPlayerSpouse", function(guid) return wedding(guid).spouse or -1 end)
	classes.replace("setPlayerMarriageStatus", function(guid, value) set_wedding(guid, "status", value) end)
	classes.replace("setPlayerSpouse", function(guid, value) set_wedding(guid, "spouse", value) end)
	-- Both have to be in the game for a proposal, or have made one before.
	classes.replace("getPlayerGUIDByName", function(name)
		local player = Player(name)
		if player then
			return player:getGuid()
		end
		local found = 0
		each("wedding.", function(record, guid)
			if record.name and record.name:lower() == tostring(name):lower() then
				found = tonumber(guid)
			end
		end)
		return found
	end)
	classes.replace("getPlayerNameById", function(guid)
		local player = Player(tonumber(guid))
		return player and player:getName() or wedding(guid).name or "someone"
	end)
end

-------------------------------------------------------------------- deaths

-- The engine writes deaths down and counts them for wars; pictures of them are
-- taken by the client, when it is told to.
local function deaths()
	local event = CreatureEvent("PlayerDeath")
	local function behind(killer)
		return killer and (killer:getPlayer() or killer:getMaster() and killer:getMaster():getPlayer())
	end
	function event.onDeath(player, _, killer, most)
		player:takeScreenshot(behind(killer) and SCREENSHOT_TYPE_DEATHPVP or SCREENSHOT_TYPE_DEATHPVE)
		local other = behind(most)
		if other then
			other:takeScreenshot(SCREENSHOT_TYPE_PLAYERKILL)
		end
		return true
	end
	event:register()
end

----------------------------------------------------------- the others in it

-- How long until a time, in words.
function getFormattedTimeRemaining(time)
	local left = math.max(0, time - os.time())
	local function some(amount, unit)
		return amount > 0 and ("%d %s%s"):format(amount, unit, amount == 1 and "" or "s") or nil
	end
	local days, hours, minutes = math.floor(left / 86400), math.floor(left % 86400 / 3600), math.floor(left % 3600 / 60)
	if days > 1 then
		return some(days, "day")
	end
	local words = {}
	words[#words + 1] = some(days, "day")
	words[#words + 1] = some(hours, "hour")
	words[#words + 1] = some(minutes, "minute")
	return #words > 0 and table.concat(words, " and ") or "less than 1 minute"
end

-- The engine knows what each level learns.
function Player:getGrindingXpBoost()
	return native.head_start(self)
end

-- Nobody has points until the hazard system exists.
function Player:getHazardSystemPoints()
	return 0
end

function Player:removeIconBakragore()
	self:removeCondition(CONDITION_BAKRAGORE)
	return true
end

-- How long a concoction still works. What it does comes with its condition,
-- except for those the engine or a script looks up by its number.
local counted = {}

function Player:updateConcoction(item, seconds)
	seconds = math.max(0, math.floor(seconds or 0))
	native.set_concoction(self, item, seconds)
	local since = counted[self:getId()] or {}
	counted[self:getId()] = since
	since[item] = seconds > 0 and native.now() or nil
	return true
end

-- The script takes time off a minute at a time. Who leaves pays for the part of
-- the last one: otherwise coming back every so often would make it last forever.
kinetix.listen("logout", function(who)
	local player = Player(native.creature(who, "number"))
	local since = player and counted[player:getId()] or {}
	for item, moment in pairs(since) do
		local concoction = Concoction.find(item)
		if concoction and concoction:tickType() == ConcoctionTickType.Online then
			local spent = math.ceil((native.now() - moment) / 1000)
			concoction:timeLeft(player, math.max(0, concoction:timeLeft(player) - spent))
		end
	end
	if player then
		counted[player:getId()] = nil
	end
end)

-- What events add is of the whole world, not of each player.
function Player:getBaseXpGain()
	return rawget(_G, "SCHEDULE_EXP_RATE") or 100
end

function Player:setBaseXpGain()
	return true
end

-- During its party, the anniversary changes what everyone learns.
local function anniversary(Event)
	for _, name in ipairs({ "startParty", "stopParty" }) do
		local run = Event[name]
		Event[name] = function(...)
			local answer = run(...)
			native.set_event_experience(math.max(0, SCHEDULE_EXP_RATE or 100))
			return answer
		end
	end
end

-- Whoever sees a part of the map change is told so as it happens.
function Player:sendCreatureAppear()
	return true
end

-- Every place where a monster of the bestiary is born, a few at a time: all of
-- them at once would take tens of megabytes.
local function births()
	local done, some, index = 0, {}, 0
	return function()
		index = index + 1
		if index > #some then
			some, index = native.birthplaces(done, 1000), 1
			done = done + #some
		end
		return some[index]
	end
end

function Game.getMonsterSpawns()
	local list = {}
	for birth in births() do
		list[#list + 1] = birth
	end
	return list
end

-- The map of the Cyclopedia asks whether each monster has one or more places in
-- a part of the world, and how often it returns: two of them are enough.
local function parts_of_map(Map)
	local count = Map.getSubareaCreatures
	local function few()
		local list, known = {}, {}
		for birth in births() do
			local part = Map.subareaAt({ x = birth[2], y = birth[3] })
			if part then
				local key = part .. ":" .. birth[1]
				local places = known[key]
				if not places then
					known[key] = { birth }
					list[#list + 1] = birth
				elseif not places[2] then
					places[2] = birth
					list[#list + 1] = birth
				else
					places[2][5] = math.min(places[2][5], birth[5])
				end
			end
		end
		return list
	end
	Map.getSubareaCreatures = function()
		local all = Game.getMonsterSpawns
		Game.getMonsterSpawns = few
		local done, creatures = pcall(count)
		Game.getMonsterSpawns = all
		return done and creatures or error(creatures, 0)
	end
end

-- Areas as `{ x, y, z, width, height, improved }`.
function Game.setRespawnAreas(areas)
	local corners, sizes, hastened = {}, {}, {}
	for index, area in ipairs(areas) do
		corners[index], sizes[index], hastened[index] = { area[1], area[2], area[3] }, { area[4], area[5] }, area[6] == true
	end
	return native.hasten_births(corners, sizes, hastened)
end

function records.after_library()
	weddings()
	Player.getFinalLowLevelBonus = Player.getGrindingXpBoost
	classes.own(Player.getFinalLowLevelBonus)
end

function records.after_scripts()
	if rawget(_G, "Tibiadrome") then
		tibiadrome(Tibiadrome)
	end
	if rawget(_G, "TibiaAnniversary") and TibiaAnniversary.startParty then
		anniversary(TibiaAnniversary)
	end
	if rawget(_G, "CyclopediaMap") and CyclopediaMap.getSubareaCreatures then
		parts_of_map(CyclopediaMap)
	end
	-- A folder of scripts may come without the quests.
	if rawget(_G, "Storage") and Storage.Dawnport and Storage.OutfitQuest then
		account_storage()
		memorial()
	end
	deaths()
end

return records
