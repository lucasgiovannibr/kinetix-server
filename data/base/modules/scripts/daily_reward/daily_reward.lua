DailyRewardSystem = {
	Developer = "Westwol, Marcosvf132",
	Version = "1.3",
	lastUpdate = "12/10/2020 - 20:30",
	ToDo = "Move this system to CPP",
}

local ServerPackets = {
	ShowDialog = 0xED, -- universal
	DailyRewardCollectionState = 0xDE, -- undone
	OpenRewardWall = 0xE2, -- Done
	CloseRewardWall = 0xE3, -- opcode only: the client closes the wall
	DailyRewardBasic = 0xE4, -- Done
	DailyRewardHistory = 0xE5, -- Done
	-- RestingAreaState = 0xA9 -- Moved to cpp
}

local ClientPackets = {
	OpenRewardWall = 0xD8,
	OpenRewardHistory = 0xD9,
	SelectReward = 0xDA,
	CollectionResource = 0x14,
	JokerResource = 0x15,
}

--[[-- Constants
Please do not edit any of the next constants:
	]]

--[[ Overall ]]
--
local DAILY_REWARD_COUNT = 7
local REWARD_FROM_SHRINE = 0
local REWARD_FROM_PANEL = 1

--[[ Bonuses ]]
--
local DAILY_REWARD_NONE = 1
local DAILY_REWARD_HP_REGENERATION = 2
local DAILY_REWARD_MP_REGENERATION = 3
local DAILY_REWARD_STAMINA_REGENERATION = 4
local DAILY_REWARD_DOUBLE_HP_REGENERATION = 5
local DAILY_REWARD_DOUBLE_MP_REGENERATION = 6
local DAILY_REWARD_SOUL_REGENERATION = 7

--[[ Reward Types ]]
--
-- Wire types of the reward bundles (read by the client)
local BUNDLE_ITEM = 1
local BUNDLE_PREY_WILDCARDS = 2
local BUNDLE_XP_BOOST_LEGACY = 3
local BUNDLE_COSMETIC_TOKENS = 4
local BUNDLE_XP_BOOST = 6
-- "no choice, click to redeem all"
local REDEEM_ALL = 2

local TEMPLE_TELEPORT_SCROLL = 25718
local XP_BOOST_MINUTES = 30
-- Resource id of the Cosmetic Token balance before 15.40 (custom, only sent to OTClient)
local RESOURCE_COSMETIC_TOKENS = 22
-- 15.40 (names table of client.exe): RESOURCE_COSMETIC_TOKENS, read as s32
local RESOURCE_COSMETIC_TOKENS_1540 = 0x59

--[[ Account Status ]]
--
local DAILY_REWARD_STATUS_FREE = 0
local DAILY_REWARD_STATUS_PREMIUM = 1

DailyReward = {
	testMode = false,
	serverTimeThreshold = (24 * 60 * 60), -- Counting down 24hours from last server save

	storages = {
		-- Player
		currentDayStreak = 14897,
		nextRewardTime = 14899,
		collectionTokens = 14901,
		staminaBonus = 14902,
		jokerTokens = 14903,
		-- Global
		lastServerSave = 14110,
		avoidDouble = 13412,
		notifyReset = 13413,
		avoidDoubleJoker = 13414,
	},

	strikeBonuses = {
		-- day
		[1] = { text = "No bonus for first day" },
		[2] = { text = "Hit Point Regeneration" },
		[3] = { text = "Mana Regeneration" },
		[4] = { text = "Stamina Regeneration" },
		[5] = { text = "Double Hit Point Regeneration" },
		[6] = { text = "Double Mana Regeneration" },
		[7] = { text = "Soul Points Regeneration" },
	},

	-- Chance (%) of double weapon proficiency XP by reward streak; the last one holds for longer streaks.
	streakBonusChances = { 1, 2, 3, 4, 5, 6, 7 },

	-- Amounts are free account / premium account.
	rewards = {
		-- day
		[1] = { cosmeticTokens = { 2, 4 } },
		[2] = { preyWildcards = { 1, 2 } },
		[3] = { teleportScroll = { 1, 1 } },
		[4] = { xpBoost = { 10, 25 } },
		[5] = { cosmeticTokens = { 3, 6 } },
		[6] = { preyWildcards = { 1, 2 } },
		[7] = { xpBoost = { 20, 50 } },
	},
}

local function isRewardPremium(player)
	return (configManager.getBoolean(configKeys.VIP_SYSTEM_ENABLED) and player:isVip()) or player:isPremium()
end

local function isOtClient(player)
	-- set by the OTClient hello after the login (0x32 opcode 0 "OTCR"), not by the OS
	return player:getClient().otcr == true
end

function Player.getCosmeticTokens(self)
	return self:kv():scoped("daily-reward"):get("cosmetic-tokens") or 0
end

function Player.setCosmeticTokens(self, value)
	self:kv():scoped("daily-reward"):set("cosmetic-tokens", math.max(0, value))
	if self:getClient().version >= 1540 then
		local msg = NetworkMessage()
		msg:addByte(0xEE)
		msg:addByte(RESOURCE_COSMETIC_TOKENS_1540)
		msg:addU32(math.min(self:getCosmeticTokens(), 0x7FFFFFFF))
		msg:sendToPlayer(self)
	elseif isOtClient(self) then
		self:sendCollectionResource(RESOURCE_COSMETIC_TOKENS, self:getCosmeticTokens())
	end
end

function onRecvbyte(player, msg, byte)
	if byte == ClientPackets.OpenRewardWall then
		-- the client asks again after a Store purchase or when a countdown ends: next to the shrine
		-- the wall it opened stays a shrine wall
		DailyReward.loadDailyReward(player:getId(), DailyReward.isAtShrine(player) and REWARD_FROM_SHRINE or REWARD_FROM_PANEL)
	elseif byte == ClientPackets.OpenRewardHistory then
		player:sendRewardHistory()
	elseif byte == ClientPackets.SelectReward then
		player:selectDailyReward(msg)
	end
end

-- Core functions
DailyReward.insertHistory = function(playerId, dayStreak, description)
	return db.query(string.format("INSERT INTO `daily_reward_history`(`player_id`, `daystreak`, `timestamp`, `description`) VALUES (%s, %s, %s, %s)", playerId, dayStreak, os.time(), db.escapeString(description)))
end

DailyReward.retrieveHistoryEntries = function(playerId)
	local player = Player(playerId)
	if not player then
		return false
	end

	local entries = {}
	local resultId = db.storeQuery("SELECT * FROM `daily_reward_history` WHERE `player_id` = " .. player:getGuid() .. " ORDER BY `timestamp` DESC LIMIT 15;")
	if resultId then
		repeat
			local entry = {
				description = Result.getString(resultId, "description"),
				timestamp = Result.getNumber(resultId, "timestamp"),
				daystreak = Result.getNumber(resultId, "daystreak"),
			}
			table.insert(entries, entry)
		until not Result.next(resultId)
		Result.free(resultId)
	end
	return entries
end

-- Reward walls opened at a shrine, by player id: only these claims are free. The byte the client
-- sends with the claim is not trusted, since any client could send "shrine".
local SHRINE_CLAIM_SECONDS = 15 * 60
local SHRINE_CLAIM_DISTANCE = 2
local shrineSessions = {}

-- The wall was opened at a shrine a short time ago and the player is still next to it
DailyReward.isAtShrine = function(player)
	local session = shrineSessions[player:getId()]
	if not session then
		return false
	end
	if os.time() - session.time > SHRINE_CLAIM_SECONDS then
		shrineSessions[player:getId()] = nil
		return false
	end
	local position = player:getPosition()
	local shrine = session.position
	return position.z == shrine.z and math.max(math.abs(position.x - shrine.x), math.abs(position.y - shrine.y)) <= SHRINE_CLAIM_DISTANCE
end

-- shrinePosition: given by the shrine action; the wall opened there makes the claim free
DailyReward.loadDailyReward = function(playerId, target, shrinePosition)
	local player = Player(playerId)
	if not player then
		return false
	end

	if shrinePosition then
		shrineSessions[player:getId()] = { position = shrinePosition, time = os.time() }
	end

	if target == REWARD_FROM_SHRINE then -- if you receive 0 (shrine) send 1
		target = 1
	else
		target = 0 -- if you receive 1 (panel) send 0
	end

	player:sendCollectionResource(ClientPackets.JokerResource, player:getJokerTokens())
	player:sendCollectionResource(ClientPackets.CollectionResource, player:getCollectionTokens())
	player:setCosmeticTokens(player:getCosmeticTokens())
	player:sendDailyReward()
	player:sendOpenRewardWall(target)
	player:sendDailyRewardCollectionState(DailyReward.isRewardTaken(player:getId()) and DAILY_REWARD_COLLECTED or DAILY_REWARD_NOTCOLLECTED)
	return true
end

DailyReward.pickedReward = function(playerId)
	local player = Player(playerId)
	if not player then
		return false
	end

	-- Reset day streak to 0 when reaches last reward
	if player:getDayStreak() ~= 6 then
		player:setDayStreak(player:getDayStreak() + 1)
	else
		player:setDayStreak(0)
	end

	player:setStreakLevel(player:getStreakLevel() + 1)
	player:setStorageValue(DailyReward.storages.avoidDouble, GetDailyRewardLastServerSave())
	player:setDailyRewardClaimedServerSave(GetDailyRewardServerSaveCount())
	player:setDailyReward(DAILY_REWARD_COLLECTED)
	player:setNextRewardTime(GetDailyRewardLastServerSave() + DailyReward.serverTimeThreshold)
	player:getPosition():sendMagicEffect(CONST_ME_FIREWORK_YELLOW)
	return true
end

DailyReward.isShrine = function(target)
	if target ~= 0 then
		return false
	end
	return true
end

DailyReward.isRewardTaken = function(playerId)
	local player = Player(playerId)
	if not player then
		return false
	end
	local playerStorage = player:getStorageValue(DailyReward.storages.avoidDouble)
	if playerStorage == GetDailyRewardLastServerSave() then
		return true
	end
	return false
end

-- Returns how many claim windows (periods between two server saves) passed without a claim.
DailyReward.getMissedDays = function(player, lastServerSave)
	local claimedServerSave = player:getDailyRewardClaimedServerSave()
	if claimedServerSave then
		return math.max(0, GetDailyRewardServerSaveCount() - claimedServerSave - 1)
	end

	-- Legacy players (claimed before the server save counter existed): rounding tolerates late or irregular server saves
	local nextRewardTime = player:getNextRewardTime()
	if nextRewardTime >= lastServerSave then
		return 0
	end
	return math.floor((lastServerSave - nextRewardTime) / DailyReward.serverTimeThreshold + 0.5)
end

-- The current window is the one the player must claim in to keep the streak.
DailyReward.settleMissedDays = function(player, lastServerSave)
	player:setDailyRewardClaimedServerSave(GetDailyRewardServerSaveCount() - 1)
	player:setNextRewardTime(lastServerSave)
end

DailyReward.init = function(playerId)
	local player = Player(playerId)

	if not player then
		return false
	end

	if player:getJokerTokens() < 3 and tonumber(os.date("%m")) ~= player:getStorageValue(DailyReward.storages.avoidDoubleJoker) then
		player:setStorageValue(DailyReward.storages.avoidDoubleJoker, tonumber(os.date("%m")))
		player:setJokerTokens(player:getJokerTokens() + 1)
	end

	local lastServerSave = GetDailyRewardLastServerSave()
	if not player:getDailyRewardClaimedServerSave() and player:getNextRewardTime() == 0 then
		-- Never claimed: start tracking from the current window so a configured start streak is kept until it is missed
		DailyReward.settleMissedDays(player, lastServerSave)
	end

	local missedDays = DailyReward.getMissedDays(player, lastServerSave)
	if missedDays > 0 and player:getStorageValue(DailyReward.storages.notifyReset) ~= lastServerSave then
		player:setStorageValue(DailyReward.storages.notifyReset, lastServerSave)
		if player:getJokerTokens() >= missedDays then
			player:setJokerTokens(player:getJokerTokens() - missedDays)
			player:sendTextMessage(MESSAGE_LOGIN, "You lost " .. missedDays .. " joker tokens to prevent losing your streak.")
		else
			player:setStreakLevel(0)
			if player:getLastLoginSaved() > 0 then -- message wont appear at first character login
				player:setJokerTokens(0)
				player:sendTextMessage(MESSAGE_LOGIN, "You just lost your daily reward streak.")
			end
		end
		DailyReward.settleMissedDays(player, lastServerSave)
	end

	-- Daily reward golden icon
	if DailyReward.isRewardTaken(player:getId()) then
		player:sendDailyRewardCollectionState(DAILY_REWARD_COLLECTED)
		player:setDailyReward(DAILY_REWARD_COLLECTED)
	else
		player:sendDailyRewardCollectionState(DAILY_REWARD_NOTCOLLECTED)
		player:setDailyReward(DAILY_REWARD_NOTCOLLECTED)
	end
	player:loadDailyRewardBonuses()
	player:setCosmeticTokens(player:getCosmeticTokens())
end

DailyReward.processReward = function(playerId, target)
	DailyReward.pickedReward(playerId)
	DailyReward.loadDailyReward(playerId, target)
	local player = Player(playerId)
	if player then
		player:loadDailyRewardBonuses()
	end
	return true
end

function Player.sendOpenRewardWall(self, shrine)
	if self:getClient().version < 1200 then
		return true
	end

	-- 15.40 (client.exe): the u16 that follows the streak state is not the joker balance (that one is the
	-- resource 0x15) but the jokers needed to keep the streak. Missed days are paid at login (DailyReward.init),
	-- so nothing is owed when the wall opens. ASSUMED(15.40): field identified by the dialog property names.
	local official = self:getClient().version >= 1540
	local stateJokers = official and 0 or self:getJokerTokens()

	local msg = NetworkMessage()
	msg:addByte(ServerPackets.OpenRewardWall) -- initial packet
	msg:addByte(shrine) -- isPlayer taking bonus from reward shrine (1) - taking it from a instant bonus reward (0)
	if DailyReward.testMode or not (DailyReward.isRewardTaken(self:getId())) then
		msg:addU32(0)
	else
		msg:addU32(GetDailyRewardLastServerSave() + DailyReward.serverTimeThreshold)
	end
	msg:addByte(self:getDayStreak()) -- current reward? day = 0, day 1, ... this should be resetted to 0 every week imo
	if DailyReward.isRewardTaken(self:getId()) then -- state (player already took reward? but just make sure noone wpe)
		msg:addByte(1)
		msg:addString("Sorry, you have already taken your daily reward or you are unable to collect it.", "Player.sendOpenRewardWall - Sorry, you have already taken your daily reward or you are unable to collect it.") -- Unknown message
		if not official and self:getJokerTokens() > 0 then
			msg:addByte(1)
			msg:addU16(stateJokers)
		else
			-- 15.40: streak state 0 = already collected, without the u16 (1 is "expired")
			msg:addByte(0)
		end
	else
		msg:addByte(0)
		msg:addByte(2)
		msg:addU32(GetDailyRewardLastServerSave() + DailyReward.serverTimeThreshold) --timeLeft to pickUp reward without loosing streak
		msg:addU16(stateJokers)
	end
	msg:addU16(self:getStreakLevel()) -- day strike
	msg:sendToPlayer(self)
end

-- Closes the Reward Wall of the client. Not called by the scripts: no official source
-- says when the server sends it, so it stays for the script that needs it.
function Player.sendCloseRewardWall(self)
	local msg = NetworkMessage()
	msg:addByte(ServerPackets.CloseRewardWall)
	msg:sendToPlayer(self)
end

function Player.sendCollectionResource(self, byte, value)
	if self:getClient().version < 1200 then
		return true
	end

	-- TODO: Migrate to protocolgame.cpp
	local msg = NetworkMessage()
	msg:addByte(0xEE) -- resource byte
	msg:addByte(byte)
	msg:addU64(value)
	msg:sendToPlayer(self)
end

function Player.selectDailyReward(self, msg)
	local playerId = self:getId()

	if DailyReward.isRewardTaken(playerId) and not DailyReward.testMode then
		self:sendError("You have already collected your daily reward.")
		return false
	end

	-- 0 -> shrine / 1 -> tibia panel, as the client claims it. Only the server knows whether the wall
	-- was opened at a shrine: a "shrine" claim from anywhere else pays like the panel.
	msg:getByte()
	local atShrine = DailyReward.isAtShrine(self)
	local target = atShrine and REWARD_FROM_SHRINE or REWARD_FROM_PANEL
	local usesToken = not atShrine
	if usesToken and self:getCollectionTokens() < 1 then
		self:sendError("You do not have enough collection tokens to proceed.")
		return false
	end

	local day = self:getDayStreak() + 1
	local reward = DailyReward.rewards[day]
	if not reward then
		self:sendError("Something went wrong and we cannot process this request.")
		return false
	end

	local account = isRewardPremium(self) and 2 or 1

	-- The item goes first: if it cannot be delivered nothing else is given
	if reward.teleportScroll then
		local inbox = self:getStoreInbox()
		local scroll = inbox and inbox:addItem(TEMPLE_TELEPORT_SCROLL, reward.teleportScroll[account])
		if not scroll then
			logger.warn("Could not deliver the daily reward teleport scroll to player {}", self:getName())
			self:sendError("Something went wrong and we could not deliver your daily reward.")
			return false
		end
		scroll:setAttribute(ITEM_ATTRIBUTE_STORE, systemTime())
	elseif reward.cosmeticTokens then
		self:setCosmeticTokens(self:getCosmeticTokens() + reward.cosmeticTokens[account])
	elseif reward.preyWildcards then
		self:addPreyCards(reward.preyWildcards[account])
	elseif reward.xpBoost then
		-- Own timer: it stacks with the Store XP boost instead of extending it
		self:kv():set("daily-reward-xp-boost-percent", reward.xpBoost[account])
		self:kv():set("daily-reward-xp-boost", XP_BOOST_MINUTES)
		self:setXpBoostPercent(self:getXpBoostPercent()) -- resends the stats
	end

	if usesToken then
		self:setCollectionTokens(self:getCollectionTokens() - 1)
	end

	-- The history keeps the streak before the claim (it is sent with +1)
	DailyReward.insertHistory(self:getGuid(), self:getStreakLevel(), string.format("Claimed reward no.%d. Remaining Jokers: %d.", day, self:getJokerTokens()))
	DailyReward.processReward(playerId, target)
	return true
end

function Player.sendError(self, error)
	local msg = NetworkMessage()
	msg:addByte(ServerPackets.ShowDialog)
	msg:addByte(0x14)
	msg:addString(error, "Player.sendError - error")
	msg:sendToPlayer(self)
end

function Player.sendDailyRewardCollectionState(self, state)
	if self:getClient().version < 1200 then
		return true
	end

	local msg = NetworkMessage()
	msg:addByte(ServerPackets.DailyRewardCollectionState)
	msg:addByte(state)
	msg:sendToPlayer(self)
end

function Player.sendRewardHistory(self)
	if self:getClient().version < 1200 then
		return true
	end

	local msg = NetworkMessage()
	msg:addByte(ServerPackets.DailyRewardHistory)

	local entries = DailyReward.retrieveHistoryEntries(self:getId())
	if #entries == 0 then
		self:sendError("You don't have any entries yet.")
		return false
	end

	msg:addByte(#entries)
	for k, entry in ipairs(entries) do
		msg:addU32(entry.timestamp)
		msg:addByte(0) -- (self:isPremium() and 0 or 0)
		msg:addString(entry.description, "Player.sendRewardHistory - entry.description")
		msg:addU16(entry.daystreak + 1)
	end
	msg:sendToPlayer(self)
end

local function getRewardBundles(day, account, otClient)
	local reward = DailyReward.rewards[day]
	local bundles = {}
	if reward.cosmeticTokens and otClient then
		bundles[#bundles + 1] = { type = BUNDLE_COSMETIC_TOKENS, count = reward.cosmeticTokens[account] }
	elseif reward.preyWildcards then
		bundles[#bundles + 1] = { type = BUNDLE_PREY_WILDCARDS, count = reward.preyWildcards[account] }
	elseif reward.teleportScroll then
		bundles[#bundles + 1] = { type = BUNDLE_ITEM, itemId = TEMPLE_TELEPORT_SCROLL, count = reward.teleportScroll[account] }
	elseif reward.xpBoost then
		bundles[#bundles + 1] = { type = otClient and BUNDLE_XP_BOOST or BUNDLE_XP_BOOST_LEGACY, percent = reward.xpBoost[account] }
	end
	return bundles
end

-- 15.40 (official format): no redeem mode byte; type 1 item (u16 id, string, u8), 2 Prey Wildcards (u8), 3 XP Boost
-- (u16 minutes, u16 percent) and 4 Cosmetic Tokens (u8)
local OFFICIAL_BUNDLE_TYPE = {
	[BUNDLE_ITEM] = 1,
	[BUNDLE_PREY_WILDCARDS] = 2,
	[BUNDLE_XP_BOOST] = 3,
	[BUNDLE_COSMETIC_TOKENS] = 4,
}

function Player.readDailyReward(self, msg, currentDay, state)
	local account = state == DAILY_REWARD_STATUS_PREMIUM and 2 or 1
	local bundles = getRewardBundles(currentDay, account, isOtClient(self))
	local official = self:getClient().version >= 1540

	if not official then
		msg:addByte(REDEEM_ALL)
	end
	msg:addByte(#bundles)
	for _, bundle in ipairs(bundles) do
		msg:addByte(official and OFFICIAL_BUNDLE_TYPE[bundle.type] or bundle.type)
		if bundle.type == BUNDLE_ITEM then
			msg:addU16(bundle.itemId)
			msg:addString(ItemType(bundle.itemId):getName(), "Player.readDailyReward - itemName")
			msg:addByte(bundle.count)
		elseif bundle.type == BUNDLE_XP_BOOST then
			msg:addU16(XP_BOOST_MINUTES)
			if official then
				msg:addU16(bundle.percent)
			else
				msg:addByte(bundle.percent)
			end
		elseif bundle.type == BUNDLE_XP_BOOST_LEGACY then
			msg:addU16(XP_BOOST_MINUTES)
		else
			msg:addByte(bundle.count)
		end
	end
end

function Player.sendDailyReward(self)
	if self:getClient().version < 1200 then
		return true
	end

	local msg = NetworkMessage()
	msg:addByte(ServerPackets.DailyRewardBasic)
	msg:addByte(DAILY_REWARD_COUNT)
	for currentDay = 1, DAILY_REWARD_COUNT do
		self:readDailyReward(msg, currentDay, DAILY_REWARD_STATUS_FREE) -- Free rewards
		self:readDailyReward(msg, currentDay, DAILY_REWARD_STATUS_PREMIUM) -- Premium rewards
	end
	local maxBonus = 7
	if self:getClient().version >= 1540 then
		-- 15.40 (client.exe, TDailyRewardStorage): the list is the Reward Streak Bonus table, read by the client as
		-- list[min(streak, n) - 1], and the u16 is the current reward streak (same field as the last u16 of 0xE2).
		-- The chance of double weapon proficiency XP is 1% per streak day, up to 7% (weapon_proficiency.cpp).
		-- ASSUMED(15.40): the value of each level; the official text only states the 7% cap.
		msg:addByte(#DailyReward.streakBonusChances)
		for _, chance in ipairs(DailyReward.streakBonusChances) do
			msg:addU32(chance)
		end
		msg:addU16(math.min(self:getStreakLevel(), 0xFFFF))
	else
		-- Resting area bonuses
		msg:addByte(maxBonus - 1)
		for i = 2, maxBonus do
			msg:addString(DailyReward.strikeBonuses[i].text, "Player.sendDailyReward - DailyReward.strikeBonuses[i].text")
			msg:addByte(i)
		end
		msg:addByte(1) -- Unknown
	end
	msg:sendToPlayer(self)
end
