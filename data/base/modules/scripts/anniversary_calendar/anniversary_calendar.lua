-- Anniversary Calendar (Winter Update 2026; "Reward of the Month" inside the official client), only for OTClient 15.40:
-- one reward per day from December 1 to January 7, +1% XP for each reward claimed (up to 30) and the Anniversary Mount
-- for 30 claims.
--
-- Packet 0x5A (server -> client), the layout of the official 15.40 client (client.exe, functions 140676940 and 140567270):
--   bool hint (help icon "Claim your reward before server save on January 15..."), u8 XP bonus percent,
--   u8 limit of Prey Wildcards, u8 days,
--   per day: u8 n, n x { s32 amount, u8 unit character ('%' shows a percentage, 'x' a multiplier), string tooltip text,
--            u8 reward type }, u8 state (0 claimed, 1 missed, 2 available, 3 locked), bool (the client asks a
--            confirmation before claiming when it is 1), bool isToday (yellow border), bool hasTimer,
--            [u32 seconds: for a locked day the time until it unlocks, for an available one the time left to claim it]
-- The client counts the claims by the days with state 0, has the 30 claims of the mount fixed and opens the window at
-- every 0x5A: send it only when the window should be on the screen.
-- The date of each day is not sent: the client has the titles "December 01" to "January 09" and uses the index.
-- A percentage goes in tenths (the client divides the amount by 10.0): 35 = 3.5%, 1000 = 100%.
-- The reward type numbers are the official ones (enum table of client.exe, 15.40).
-- Packet 0x5E (client -> server): u8 index of the day (0 = first day).
AnniversaryCalendar = AnniversaryCalendar or {}

local SERVER_PACKET = 0x5A
local CLIENT_PACKET = 0x5E

local KIND = {
	bountyPoints = 0,
	cosmeticTokens = 1,
	preyWildcards = 2,
	proficiencyXp = 3,
	huntingPoints = 4,
	presents = 5,
	bonusLoot = 6,
	bestiaryProgress = 7,
	bountyTaskXp = 8,
	transcendence = 9,
	onslaught = 10,
	ruse = 11,
	momentum = 12,
	amplification = 13,
}

-- Temporary bonuses: the KV key of each one (player KV "anniversary-calendar", "buff-<key>" = percentage). The C++ reads
-- the forge ones, the bestiary and the proficiency (Player::getRewardMonthBonus); the loot and the bounty XP are read here.
local BUFF_KEY = {
	[KIND.proficiencyXp] = "proficiency-xp",
	[KIND.bonusLoot] = "loot",
	[KIND.bestiaryProgress] = "bestiary",
	[KIND.bountyTaskXp] = "bounty-xp",
	[KIND.transcendence] = "transcendence",
	[KIND.onslaught] = "onslaught",
	[KIND.ruse] = "ruse",
	[KIND.momentum] = "momentum",
	[KIND.amplification] = "amplification",
}

AnniversaryCalendar.config = {
	startYear = 2026,
	startMonth = 12,
	startDay = 1,
	days = 38, -- December 1 to January 7
	requiredClaims = 30,
	claimWindow = 2 * 86400, -- the reward of the day and the one of the day before
	xpPercentPerClaim = 1,
	maxXpPercent = 30,
	xpEnd = { year = 2027, month = 1, day = 15 }, -- the XP bonus ends at the server save of this day
	buffSeconds = 2 * 3600, -- counted only while the character has the battle sign
	buffTick = 5,
	presentItemId = 3599, -- candy cane
	mountDay = 38, -- Desmond Cheers hands out the mounts from the server save of this day until xpEnd
	mounts = {
		horse = { achievement = "Party in the Saddle", red = 237, blue = 238, green = 239, pink = 240, yellow = 241 },
		spider = { achievement = "Eight Legs to Party", red = 242, blue = 243, green = 244, pink = 245, yellow = 246 },
	},
}

local function tokens()
	return { { kind = KIND.cosmeticTokens, amount = 5, text = "Cosmetic Reward Tokens" } }
end
local function wildcards()
	return { { kind = KIND.preyWildcards, amount = 3, text = "Prey Wildcards" } }
end
local function huntingPoints()
	return { { kind = KIND.huntingPoints, amount = 1000, text = "Hunting Task Points" } }
end
local function bountyPoints()
	return { { kind = KIND.bountyPoints, amount = 200, text = "Bounty Points" } }
end
local function buff(kind, percent, text)
	return { { kind = kind, amount = percent, text = text .. " for 2h" } }
end
local function loot()
	return buff(KIND.bonusLoot, 50, "Bonus Loot")
end
local function bestiary()
	return buff(KIND.bestiaryProgress, 50, "Extra Bestiary Progress Chance")
end
local function proficiency()
	return buff(KIND.proficiencyXp, 100, "Weapon Proficiency XP")
end
local function bountyXp()
	return buff(KIND.bountyTaskXp, 100, "Bounty Task XP")
end
local function forgeCombo()
	return {
		{ kind = KIND.onslaught, amount = 1.5, text = "Onslaught" },
		{ kind = KIND.ruse, amount = 1.5, text = "Ruse" },
		{ kind = KIND.momentum, amount = 6, text = "Momentum" },
		{ kind = KIND.transcendence, amount = 0.4, text = "Transcendence" },
		{ kind = KIND.amplification, amount = 9, text = "Amplification for 2h" },
	}
end
local function finale()
	local list = {
		{ kind = KIND.bonusLoot, amount = 50, text = "Bonus Loot" },
		{ kind = KIND.bountyTaskXp, amount = 100, text = "Bounty Task XP" },
		{ kind = KIND.proficiencyXp, amount = 100, text = "Weapon Proficiency XP" },
		{ kind = KIND.bestiaryProgress, amount = 50, text = "Extra Bestiary Progress Chance" },
	}
	for _, entry in ipairs(forgeCombo()) do
		list[#list + 1] = entry
	end
	return list
end

-- Days 1 to 6 follow the screenshots of the official client. ASSUMED(15.40): days 7 to 38 and every value come from a
-- single fan page (tibia.gg, read on 2026-12-05); the official news and the wikis could not be read.
local DAYS = {
	tokens(), -- December 01
	proficiency(),
	huntingPoints(),
	buff(KIND.transcendence, 1, "Transcendence"),
	tokens(),
	{ { kind = KIND.presents, amount = 2, text = "Presents from Santa Claus" } },
	loot(),
	wildcards(),
	buff(KIND.onslaught, 4, "Onslaught"),
	tokens(), -- December 10
	bestiary(),
	tokens(),
	bountyPoints(),
	forgeCombo(),
	tokens(),
	buff(KIND.momentum, 13, "Momentum"),
	wildcards(),
	bountyXp(),
	tokens(),
	buff(KIND.amplification, 25, "Amplification"), -- December 20
	bountyPoints(),
	loot(),
	wildcards(),
	proficiency(),
	huntingPoints(),
	forgeCombo(),
	tokens(),
	buff(KIND.ruse, 3.5, "Ruse"),
	tokens(),
	loot(), -- December 30
	wildcards(),
	bountyXp(), -- January 01
	huntingPoints(),
	forgeCombo(),
	bountyPoints(),
	bestiary(),
	tokens(),
	finale(), -- January 07
}

local function rewards(day)
	return DAYS[day] or {}
end

-- every day starts at the server save
local function saveOffset()
	local hour, minute = tostring(configManager.getString(configKeys.GLOBAL_SERVER_SAVE_TIME) or ""):match("^(%d+):(%d+)")
	return (tonumber(hour) or 0) * 3600 + (tonumber(minute) or 0) * 60
end

local function startTime()
	local config = AnniversaryCalendar.config
	return os.time({ year = config.startYear, month = config.startMonth, day = config.startDay, hour = 0, min = 0, sec = 0 }) + saveOffset()
end

local function endTime()
	local finish = AnniversaryCalendar.config.xpEnd
	return os.time({ year = finish.year, month = finish.month, day = finish.day, hour = 0, min = 0, sec = 0 }) + saveOffset()
end

-- true while Desmond Cheers is in Thais: from the first day until the end of the hand-out of the mounts
function AnniversaryCalendar.isRunning()
	local now = os.time()
	return now >= startTime() and now < endTime()
end

-- official numbers of the state of a day
local STATE_CLAIMED, STATE_MISSED, STATE_AVAILABLE, STATE_LOCKED = 0, 1, 2, 3

local UNIT_PERCENT = string.byte("%")
local UNIT_COUNT = string.byte("x")

local function scoped(player)
	return player:kv():scoped("anniversary-calendar")
end

local function isOtClient(player)
	local client = player:getClient()
	return client.otcr == true and client.version >= 1540
end

local function claimedDays(player)
	return scoped(player):get("claimed") or {}
end

local function countClaims(claimed)
	local total = 0
	for _ in pairs(claimed) do
		total = total + 1
	end
	return total
end

local function isTemporary(list)
	for _, entry in ipairs(list) do
		if BUFF_KEY[entry.kind] then
			return true
		end
	end
	return false
end

-- the state of the day and the seconds for the timer
local function dayState(index, now, claimed)
	if claimed[tostring(index)] then
		return STATE_CLAIMED
	end
	local unlock = startTime() + index * 86400
	if now < unlock then
		return STATE_LOCKED, unlock - now
	end
	local expire = unlock + AnniversaryCalendar.config.claimWindow
	if now >= expire then
		return STATE_MISSED
	end
	return STATE_AVAILABLE, expire - now
end

-- true while the player has a reward that can be claimed now (today's or yesterday's)
function AnniversaryCalendar.hasClaimable(player)
	if not isOtClient(player) then
		return false
	end
	local now = os.time()
	local claimed = claimedDays(player)
	for index = 0, AnniversaryCalendar.config.days - 1 do
		if dayState(index, now, claimed) == STATE_AVAILABLE then
			return true
		end
	end
	return false
end

function AnniversaryCalendar.getXpPercent(player)
	if not isOtClient(player) then
		return 0
	end
	local config = AnniversaryCalendar.config
	if os.time() >= endTime() then
		return 0
	end
	return math.min(config.maxXpPercent, countClaims(claimedDays(player)) * config.xpPercentPerClaim)
end

-- Seconds left of the temporary bonus (0 = none)
function AnniversaryCalendar.getBuffSeconds(player)
	return math.max(0, tonumber(scoped(player):get("buff-seconds")) or 0)
end

-- Percentage of one temporary bonus ("loot", "bounty-xp", ...), 0 without an active bonus
function AnniversaryCalendar.getBuffPercent(player, key)
	if AnniversaryCalendar.getBuffSeconds(player) <= 0 then
		return 0
	end
	return math.max(0, tonumber(scoped(player):get("buff-" .. key)) or 0)
end

local function clearBuff(player)
	local kv = scoped(player)
	for _, key in pairs(BUFF_KEY) do
		kv:remove("buff-" .. key)
	end
	kv:remove("buff-seconds")
end

local function wildcardLimit()
	return GameStore and GameStore.ItemLimit and GameStore.ItemLimit.PREY_WILDCARD or 50
end

-- Opens the window of the client, or refreshes it
function AnniversaryCalendar.send(player)
	if not isOtClient(player) then
		return
	end
	local config = AnniversaryCalendar.config
	local now = os.time()
	local claimed = claimedDays(player)
	local buffActive = AnniversaryCalendar.getBuffSeconds(player) > 0
	local msg = NetworkMessage()
	msg:addByte(SERVER_PACKET)
	-- ASSUMED(15.40): the help is for who can get the mount at Desmond Cheers and has not chosen it
	msg:addByte(AnniversaryCalendar.mountState(player) == "ready" and 1 or 0)
	msg:addByte(AnniversaryCalendar.getXpPercent(player))
	msg:addByte(wildcardLimit())
	msg:addByte(config.days)
	local lockedShown = false
	for index = 0, config.days - 1 do
		local list = rewards(index + 1)
		msg:addByte(#list)
		for _, entry in ipairs(list) do
			local percent = BUFF_KEY[entry.kind] ~= nil
			msg:addU32(percent and math.floor(entry.amount * 10 + 0.5) or entry.amount)
			msg:addByte(percent and UNIT_PERCENT or UNIT_COUNT)
			msg:addString(entry.text)
			msg:addByte(entry.kind)
		end
		local state, seconds = dayState(index, now, claimed)
		if state == STATE_LOCKED then
			-- as in the official client: only the next locked day shows the countdown
			if lockedShown then
				seconds = nil
			end
			lockedShown = true
		end
		msg:addByte(state)
		-- confirmation before claiming: a new temporary bonus replaces the one that is running
		msg:addByte((state == STATE_AVAILABLE and buffActive and isTemporary(list)) and 1 or 0)
		local unlock = startTime() + index * 86400
		msg:addByte((now >= unlock and now < unlock + 86400) and 1 or 0) -- the day of today
		msg:addByte(seconds and 1 or 0)
		if seconds then
			msg:addU32(seconds)
		end
	end
	msg:sendToPlayer(player)
end

-- A character holds at most 50 Prey Wildcards: what does not fit is discarded, as the client says before claiming.
-- Who already has more keeps them
local function addPreyWildcards(player, amount)
	local limit = wildcardLimit()
	local added = math.min(amount, math.max(0, limit - player:getPreyCards()))
	if added > 0 then
		player:addPreyCards(added)
	end
end

local function grant(player, list)
	local config = AnniversaryCalendar.config
	-- what can fail goes first, so nothing is delivered twice on a new try
	for _, entry in ipairs(list) do
		if entry.kind == KIND.presents then
			local inbox = player:getStoreInbox()
			local item = inbox and inbox:addItem(config.presentItemId, entry.amount)
			if not item then
				return false
			end
		end
	end
	if isTemporary(list) then
		-- ASSUMED(15.40): one temporary bonus at a time; the new one replaces the old one (the client asks first)
		clearBuff(player)
		local kv = scoped(player)
		for _, entry in ipairs(list) do
			local key = BUFF_KEY[entry.kind]
			if key then
				kv:set("buff-" .. key, entry.amount)
			end
		end
		kv:set("buff-seconds", config.buffSeconds)
	end
	for _, entry in ipairs(list) do
		if entry.kind == KIND.cosmeticTokens then
			player:setCosmeticTokens(player:getCosmeticTokens() + entry.amount)
		elseif entry.kind == KIND.huntingPoints then
			player:addTaskHuntingPoints(entry.amount)
		elseif entry.kind == KIND.preyWildcards then
			addPreyWildcards(player, entry.amount)
		elseif entry.kind == KIND.bountyPoints then
			local taskboard = rawget(_G, "Taskboard")
			if taskboard and taskboard.admin and taskboard.admin.adjustBountyPoints then
				taskboard.admin.adjustBountyPoints(player, entry.amount)
			end
		end
	end
	return true
end

function AnniversaryCalendar.claim(player, index)
	local config = AnniversaryCalendar.config
	if index < 0 or index >= config.days then
		return false
	end
	local claimed = claimedDays(player)
	local state = dayState(index, os.time(), claimed)
	if state ~= STATE_AVAILABLE then
		player:sendCancelMessage("This reward cannot be claimed now.")
		return false
	end
	if not grant(player, rewards(index + 1)) then
		player:sendCancelMessage("Something went wrong and we could not deliver your reward.")
		return false
	end
	claimed[tostring(index)] = true
	scoped(player):set("claimed", claimed)
	player:setCalendarXpPercent(AnniversaryCalendar.getXpPercent(player))
	if countClaims(claimed) == config.requiredClaims then
		-- the mount itself is chosen at Desmond Cheers
		scoped(player):set("mount-eligible", true)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You are now eligible for the Anniversary Mount.")
	end
	return true
end

-- "soon", "open" or "over": the days in which the mount can be chosen
function AnniversaryCalendar.mountWindow()
	local now = os.time()
	if now >= endTime() then
		return "over"
	end
	return now >= startTime() + (AnniversaryCalendar.config.mountDay - 1) * 86400 and "open" or "soon"
end

-- "ready", "claims" (not enough rewards claimed) or "chosen" (one mount for each character)
function AnniversaryCalendar.mountState(player)
	if scoped(player):get("mount-chosen") then
		return "chosen"
	end
	local config = AnniversaryCalendar.config
	local claims = countClaims(claimedDays(player))
	return claims >= config.requiredClaims and "ready" or "claims", claims
end

function AnniversaryCalendar.giveMount(player, kind, color)
	local mounts = AnniversaryCalendar.config.mounts[kind]
	local mountId = mounts and color ~= "achievement" and mounts[color]
	if not mountId or AnniversaryCalendar.mountWindow() ~= "open" or AnniversaryCalendar.mountState(player) ~= "ready" then
		return false
	end
	if not player:addMount(mountId) then
		return false
	end
	scoped(player):set("mount-chosen", mountId)
	player:addAchievement(mounts.achievement)
	return true
end

-- The time of the temporary bonus only runs with the battle sign
function AnniversaryCalendar.tick(seconds)
	for _, player in ipairs(Game.getPlayers()) do
		local left = AnniversaryCalendar.getBuffSeconds(player)
		if left > 0 and player:hasCondition(CONDITION_INFIGHT) then
			left = left - seconds
			if left <= 0 then
				clearBuff(player)
				-- no 0x5A here: it would open the window in the middle of a fight
				player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Your Anniversary Calendar bonus has ended.")
			else
				scoped(player):set("buff-seconds", left)
			end
		end
	end
end

function onRecvbyte(player, msg, byte)
	if byte ~= CLIENT_PACKET or not isOtClient(player) then
		return
	end
	if msg:getUnreadBytes() < 1 then
		return
	end
	AnniversaryCalendar.claim(player, msg:getByte())
	AnniversaryCalendar.send(player)
end
