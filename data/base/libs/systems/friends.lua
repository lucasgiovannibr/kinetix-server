-- Friend system of the Social dialog (Friend List, Invitations, Search, Badges, Friends Config).
-- Server -> client: 0x74 FRIENDSYSTEMDATA; client -> server: 0x81 FRIENDSYSTEMACTION (handled by
-- base/modules/scripts/friends/friends.lua). Layouts are the ones read by the 15.40 client (client.exe 140670500
-- and 140685d20); type, action, error and group numbers are its protobuf enums (FRIENDSYSTEM_*).
-- Tables: global/migrations/66.lua. The main character comes from the website table
-- `character_options` (column `main`) when it exists, else the highest level character of the account.

FriendSystem = {
	SERVER_OPCODE = 0x74,
	CLIENT_OPCODE = 0x81,

	DataType = {
		Error = 0,
		InviteNotice = 1,
		FriendList = 2,
		InviteList = 3,
		Blacklist = 4,
		AccountSearch = 5,
		BadgeList = 6,
		FriendshipNotice = 7,
		Settings = 8,
	},

	Action = {
		LoadFriendList = 0,
		LoadInviteList = 1,
		LoadBlacklist = 2,
		SendInvite = 3,
		AcceptInvite = 4,
		DeclineInvite = 5,
		CancelInvite = 6,
		AddToBlacklist = 7,
		RemoveFromBlacklist = 8,
		RemoveFriend = 9,
		ChangeFriendGroup = 10,
		SearchAccount = 11,
		LoadBadges = 12,
		ChangeBadgeVisibility = 13,
		SetCharacterTitle = 14,
		LoadSettings = 15,
		ChangeSetting = 16,
	},

	Error = { NoMainCharacter = 0, Other = 1, AccountSearchNoResults = 2 },

	Group = { NoFriend = 0, Contact = 1, Friend = 2, CloseFriend = 3 },
}

local Group = FriendSystem.Group

-- ASSUMED(15.40): defaults of "Friends Config" before the account changes them
local DefaultSettings = {
	[Group.CloseFriend] = { true, true, true },
	[Group.Friend] = { true, true, true },
	[Group.Contact] = { true, false, true },
	[Group.NoFriend] = { false, false, false },
}

-- the order of the four boxes of FriendsConfigurationPage.qml
local SettingsOrder = { Group.CloseFriend, Group.Friend, Group.Contact, Group.NoFriend }

-- account badges of Game::m_badges (src/game/game.cpp); kvName is the key the C++ stores the unlock under
local function badge(id, name, description, kvName)
	return { id = id, name = name, description = description, kvName = kvName or name }
end

FriendSystem.Badges = {
	badge(1, "Fledgeling Hero", "The account is older than 1 year.", "Fledegeling Hero"),
	badge(2, "Veteran Hero", "The account is older than 5 years."),
	badge(3, "Senior Hero", "The account is older than 10 years."),
	badge(4, "Ancient Hero", "The account is older than 15 years."),
	badge(5, "Exalted Hero", "The account is older than 20 years."),
	badge(6, "Tibia Loyalist (Grade 1)", "The account has over 100 loyalty points."),
	badge(7, "Tibia Loyalist (Grade 2)", "The account has over 1000 loyalty points."),
	badge(8, "Tibia Loyalist (Grade 3)", "The account has over 5000 loyalty points."),
	badge(9, "Global Player (Grade 1)", "All character levels add up to 500 or more."),
	badge(10, "Global Player (Grade 2)", "All character levels add up to 1000 or more."),
	badge(11, "Global Player (Grade 3)", "All character levels add up to 2000 or more."),
	badge(12, "Master Class (Grade 1)", "All vocations have reached level 100."),
	badge(13, "Master Class (Grade 2)", "All vocations have reached level 250."),
	badge(14, "Master Class (Grade 3)", "All vocations have reached level 500."),
	badge(15, "Freshman of the Tournament", "Participated in 1 Tournament."),
	badge(16, "Regular of the Tournament", "Participated in 5 Tournaments."),
	badge(17, "Hero of the Tournament", "Participated in 10 Tournaments."),
	badge(18, "Tournament Competitor", "Earned at least 1000 Tournament points."),
	badge(19, "Tournament Challenger", "Earned at least 2500 Tournament points."),
	badge(20, "Tournament Master", "Earned at least 5000 Tournament points."),
	badge(21, "Tournament Champion", "Earned at least 10000 Tournament points."),
}

-- helpers ----------------------------------------------------------------------

local function boolByte(value)
	return value and 1 or 0
end

local hasCharacterOptions = nil

-- website table with the main and hidden flags of each character
local function characterOptionsExist()
	if hasCharacterOptions == nil then
		hasCharacterOptions = db.tableExists("character_options") == true
	end
	return hasCharacterOptions
end

local function onlinePlayersByGuid()
	local list = {}
	for _, player in ipairs(Game.getPlayers()) do
		list[player:getGuid()] = player
	end
	return list
end

local function onlinePlayersOfAccount(accountId)
	local list = {}
	for _, player in ipairs(Game.getPlayers()) do
		if player:getAccountId() == accountId then
			list[#list + 1] = player
		end
	end
	return list
end

local function vocationName(vocationId)
	local vocation = Vocation(vocationId)
	return vocation and vocation:getName() or "None"
end

local function worldName()
	return configManager.getString(configKeys.SERVER_NAME)
end

local CharacterColumns = "`p`.`id`, `p`.`name`, `p`.`level`, `p`.`vocation`, `p`.`lastlogin`, `p`.`looktype`, `p`.`lookhead`, `p`.`lookbody`, `p`.`looklegs`, `p`.`lookfeet`, `p`.`lookaddons`"

local function readCharacter(resultId, online, mainFlag)
	local character = {
		id = Result.getNumber(resultId, "id"),
		name = Result.getString(resultId, "name"),
		level = Result.getNumber(resultId, "level"),
		vocation = Result.getNumber(resultId, "vocation"),
		lastLogin = Result.getNumber(resultId, "lastlogin"),
		isMain = mainFlag,
		outfit = {
			lookType = Result.getNumber(resultId, "looktype"),
			lookHead = Result.getNumber(resultId, "lookhead"),
			lookBody = Result.getNumber(resultId, "lookbody"),
			lookLegs = Result.getNumber(resultId, "looklegs"),
			lookFeet = Result.getNumber(resultId, "lookfeet"),
			lookAddons = Result.getNumber(resultId, "lookaddons"),
			lookTypeEx = 0,
		},
	}
	-- a character in game has fresher data than the last save
	local player = online and online[character.id]
	if player then
		character.isOnline = true
		character.level = player:getLevel()
		character.vocation = player:getVocation():getId()
		local outfit = player:getOutfit()
		character.outfit = {
			lookType = outfit.lookType,
			lookHead = outfit.lookHead,
			lookBody = outfit.lookBody,
			lookLegs = outfit.lookLegs,
			lookFeet = outfit.lookFeet,
			lookAddons = outfit.lookAddons,
			lookTypeEx = outfit.lookTypeEx or 0,
		}
	end
	return character
end

-- characters of an account that are not deleted, main first; hidden ones (website) are left out unless asked
function FriendSystem.getCharacters(accountId, includeHidden)
	local online = onlinePlayersByGuid()
	local query
	if characterOptionsExist() then
		local sql = "SELECT %s, COALESCE(`o`.`main`, 0) AS `is_main`, COALESCE(`o`.`hidden`, 0) AS `is_hidden` FROM `players` `p` LEFT JOIN `character_options` `o` ON `o`.`player_id` = `p`.`id` WHERE `p`.`account_id` = %d AND `p`.`deletion` = 0 ORDER BY `is_main` DESC, `p`.`level` DESC, `p`.`id` ASC"
		query = string.format(sql, CharacterColumns, accountId)
	else
		query = string.format("SELECT %s, 0 AS `is_main`, 0 AS `is_hidden` FROM `players` `p` WHERE `p`.`account_id` = %d AND `p`.`deletion` = 0 ORDER BY `p`.`level` DESC, `p`.`id` ASC", CharacterColumns, accountId)
	end

	local list = {}
	local resultId = db.storeQuery(query)
	if resultId then
		repeat
			local hidden = Result.getNumber(resultId, "is_hidden") ~= 0
			if includeHidden or not hidden then
				local character = readCharacter(resultId, online, Result.getNumber(resultId, "is_main") ~= 0)
				character.isHidden = hidden
				list[#list + 1] = character
			end
		until not Result.next(resultId)
		Result.free(resultId)
	end

	-- the main character is the first one not hidden (website flag, else the highest level): a character the
	-- website hides is never shown as the main one
	local mainMarked = false
	for _, character in ipairs(list) do
		character.isMain = not mainMarked and not character.isHidden
		mainMarked = mainMarked or character.isMain
	end
	return list
end

function FriendSystem.getMainCharacter(accountId)
	for _, character in ipairs(FriendSystem.getCharacters(accountId, true)) do
		if character.isMain then
			return character
		end
	end
	return nil
end

local function addOutfit(msg, outfit)
	-- 15.40 (client.exe 1406577c0, called with 1): u16 looktype; four colors and addons when it is not 0
	msg:addU16(outfit.lookType or 0)
	if (outfit.lookType or 0) ~= 0 then
		msg:addByte(outfit.lookHead or 0)
		msg:addByte(outfit.lookBody or 0)
		msg:addByte(outfit.lookLegs or 0)
		msg:addByte(outfit.lookFeet or 0)
		-- ASSUMED(15.40): p2 (addons) of the visual is 1, as in AddOutfit
		msg:addByte(outfit.lookAddons or 0)
	else
		-- ASSUMED(15.40): item branch of the visual (p3), as ProtocolGame::AddOutfit
		msg:addU16(outfit.lookTypeEx or 0)
	end
end

local function newMessage(dataType)
	local msg = NetworkMessage()
	msg:addByte(FriendSystem.SERVER_OPCODE)
	msg:addByte(dataType)
	return msg
end

local function sendMessage(player, msg)
	msg:sendToPlayer(player)
	msg:delete()
end

local function isPremiumAccount(accountId)
	if configManager.getBoolean(configKeys.FREE_PREMIUM) then
		return true
	end
	local premium = false
	local resultId = db.storeQuery(string.format("SELECT `premdays`, `lastday` FROM `accounts` WHERE `id` = %d", accountId))
	if resultId then
		premium = Result.getNumber(resultId, "premdays") > 0 or Result.getNumber(resultId, "lastday") > os.time()
		Result.free(resultId)
	end
	return premium
end

local function exists(query)
	local resultId = db.storeQuery(query)
	if resultId then
		Result.free(resultId)
		return true
	end
	return false
end

function FriendSystem.areFriends(accountId, otherId)
	return exists(string.format("SELECT 1 FROM `account_friends` WHERE `account_id` = %d AND `friend_account_id` = %d", accountId, otherId))
end

function FriendSystem.hasInvite(inviterId, inviteeId)
	return exists(string.format("SELECT 1 FROM `account_friend_invites` WHERE `inviter_account_id` = %d AND `invitee_account_id` = %d", inviterId, inviteeId))
end

function FriendSystem.isBlacklisted(accountId, blockedId)
	return exists(string.format("SELECT 1 FROM `account_friend_blacklist` WHERE `account_id` = %d AND `blocked_account_id` = %d", accountId, blockedId))
end

-- the group the owner of accountId gave to otherId (NoFriend when they are not friends)
function FriendSystem.getGroupOf(accountId, otherId)
	local group = Group.NoFriend
	local resultId = db.storeQuery(string.format("SELECT `friend_group` FROM `account_friends` WHERE `account_id` = %d AND `friend_account_id` = %d", accountId, otherId))
	if resultId then
		group = Result.getNumber(resultId, "friend_group")
		Result.free(resultId)
	end
	return group
end

-- { [group] = { showCharacterInfo, showAccountInfo, allowInspect } }
function FriendSystem.getSettings(accountId)
	local settings = {}
	for group, values in pairs(DefaultSettings) do
		settings[group] = { showCharacterInfo = values[1], showAccountInfo = values[2], allowInspect = values[3] }
	end
	local resultId = db.storeQuery(string.format("SELECT `friend_group`, `show_character_info`, `show_account_info`, `allow_inspect` FROM `account_friend_settings` WHERE `account_id` = %d", accountId))
	if resultId then
		repeat
			local group = Result.getNumber(resultId, "friend_group")
			if settings[group] then
				settings[group] = {
					showCharacterInfo = Result.getNumber(resultId, "show_character_info") ~= 0,
					showAccountInfo = Result.getNumber(resultId, "show_account_info") ~= 0,
					allowInspect = Result.getNumber(resultId, "allow_inspect") ~= 0,
				}
			end
		until not Result.next(resultId)
		Result.free(resultId)
	end
	-- what everybody may see cannot be hidden from a friend group (FriendsConfigurationPage.qml enables)
	local others = settings[Group.NoFriend]
	for group, setting in pairs(settings) do
		if group ~= Group.NoFriend then
			for key, value in pairs(others) do
				if value then
					setting[key] = true
				end
			end
		end
	end
	return settings
end

-- what viewerId may see of the characters of accountId: { showCharacterInfo, showAccountInfo, allowInspect }
function FriendSystem.getAccess(accountId, viewerId)
	if accountId == viewerId then
		return { showCharacterInfo = true, showAccountInfo = true, allowInspect = true }
	end
	return FriendSystem.getSettings(accountId)[FriendSystem.getGroupOf(accountId, viewerId)]
end

-- the Cyclopedia page of a character can be opened (0xE5) by whoever received it in a list and is allowed to
local function giveCharacterInfo(player, accountId, characterId, access)
	player:setCharacterInfoAccess(characterId, accountId, access.showCharacterInfo, access.showAccountInfo, access.allowInspect)
end

-- the account changed its friends or its settings: the characters already listed to the others follow them
function FriendSystem.refreshCharacterInfo(accountId)
	for _, viewer in ipairs(Game.getPlayers()) do
		if viewer:hasCharacterInfoAccess(accountId) then
			local access = FriendSystem.getAccess(accountId, viewer:getAccountId())
			viewer:updateCharacterInfoAccess(accountId, access.showCharacterInfo, access.showAccountInfo, access.allowInspect)
		end
	end
end

-- "Allow Inspect" of the friend groups: gives every online character of the account the accounts that may inspect it.
-- The NoFriend box holds for everybody
function FriendSystem.refreshInspection(accountId)
	FriendSystem.refreshCharacterInfo(accountId)
	local characters = onlinePlayersOfAccount(accountId)
	if #characters == 0 then
		return
	end
	local settings = FriendSystem.getSettings(accountId)
	local allowed = {}
	local resultId = db.storeQuery(string.format("SELECT `friend_account_id`, `friend_group` FROM `account_friends` WHERE `account_id` = %d", accountId))
	if resultId then
		repeat
			local setting = settings[Result.getNumber(resultId, "friend_group")]
			if setting and setting.allowInspect then
				allowed[#allowed + 1] = Result.getNumber(resultId, "friend_account_id")
			end
		until not Result.next(resultId)
		Result.free(resultId)
	end
	for _, character in ipairs(characters) do
		character:setInspectFriends(settings[Group.NoFriend].allowInspect, allowed)
	end
end

-- unlocked badges of the whole account: KV of every character (online ones from memory)
function FriendSystem.getUnlockedBadges(accountId)
	local unlocked = {}
	local byKvName = {}
	for _, entry in ipairs(FriendSystem.Badges) do
		byKvName[entry.kvName] = entry.id
	end

	local resultId = db.storeQuery(string.format("SELECT `k`.`key_name` FROM `kv_store` `k` JOIN `players` `p` ON `k`.`key_name` LIKE CONCAT('player.', `p`.`id`, '.badges.unlocked.%%') " .. "WHERE `p`.`account_id` = %d", accountId))
	if resultId then
		repeat
			local key = Result.getString(resultId, "key_name")
			local name = key:match("^player%.%d+%.badges%.unlocked%.(.+)$")
			local id = name and byKvName[name]
			if id then
				unlocked[id] = true
			end
		until not Result.next(resultId)
		Result.free(resultId)
	end

	for _, player in ipairs(onlinePlayersOfAccount(accountId)) do
		local keys = player:kv():scoped("badges"):scoped("unlocked"):keys() or {}
		for _, name in ipairs(keys) do
			local id = byKvName[name]
			if id then
				unlocked[id] = true
			end
		end
	end
	return unlocked
end

function FriendSystem.getHiddenBadges(accountId)
	local hidden = {}
	local resultId = db.storeQuery(string.format("SELECT `badge_id` FROM `account_badge_visibility` WHERE `account_id` = %d AND `visible` = 0", accountId))
	if resultId then
		repeat
			hidden[Result.getNumber(resultId, "badge_id")] = true
		until not Result.next(resultId)
		Result.free(resultId)
	end
	return hidden
end

-- senders ----------------------------------------------------------------------

-- 15.40 (client.exe): u8 FRIENDSYSTEM_ERROR_*; a string16 only for FRIENDSYSTEM_ERROR_OTHER
function FriendSystem.sendError(player, errorCode, text)
	local msg = newMessage(FriendSystem.DataType.Error)
	msg:addByte(errorCode)
	if errorCode == FriendSystem.Error.Other then
		msg:addString(text or "")
	end
	sendMessage(player, msg)
end

-- FRIENDINVITE_NOTICE (1) and FRIENDSHIP_NOTICE (7) carry only the type
function FriendSystem.sendNotice(accountId, dataType)
	for _, player in ipairs(onlinePlayersOfAccount(accountId)) do
		sendMessage(player, newMessage(dataType))
	end
end

-- writes FriendCharacterData as the friend list reads it: u32 account, u32 character, name, title, vocation,
-- world, u16 level, visual
local function addFriendCharacter(msg, accountId, character)
	msg:addU32(accountId)
	msg:addU32(character.id)
	msg:addString(character.name)
	-- ASSUMED(15.40): the character title; the Lua API has no current title, so it goes empty (the QML hides it)
	msg:addString("")
	msg:addString(vocationName(character.vocation))
	msg:addString(worldName())
	msg:addU16(math.min(character.level, 0xFFFF))
	addOutfit(msg, character.outfit)
end

-- 15.40 (client.exe): u16 n x FriendListEntry {FriendCharacterData, u8 group, u32}
function FriendSystem.sendFriendList(player)
	local accountId = player:getAccountId()
	local entries = {}
	local resultId = db.storeQuery(string.format("SELECT `friend_account_id`, `friend_group`, `created_at` FROM `account_friends` WHERE `account_id` = %d", accountId))
	if resultId then
		repeat
			entries[#entries + 1] = {
				accountId = Result.getNumber(resultId, "friend_account_id"),
				group = Result.getNumber(resultId, "friend_group"),
				since = Result.getNumber(resultId, "created_at"),
			}
		until not Result.next(resultId)
		Result.free(resultId)
	end

	local list = {}
	for _, entry in ipairs(entries) do
		entry.main = FriendSystem.getMainCharacter(entry.accountId)
		if entry.main and #list < 0xFFFF then
			list[#list + 1] = entry
		end
	end

	local msg = newMessage(FriendSystem.DataType.FriendList)
	msg:addU16(#list)
	for _, entry in ipairs(list) do
		addFriendCharacter(msg, entry.accountId, entry.main)
		giveCharacterInfo(player, entry.accountId, entry.main.id, FriendSystem.getAccess(entry.accountId, accountId))
		msg:addByte(entry.group)
		-- ASSUMED(15.40): u32 +0x20 of FriendListEntry, unnamed in the QML: when the friendship began
		msg:addU32(entry.since)
	end
	sendMessage(player, msg)
end

-- 15.40 (client.exe): u16 n x FriendInviteListEntry {bool, u32 account, name, title, inviter name, u32 date}
function FriendSystem.sendInviteList(player)
	local accountId = player:getAccountId()
	local entries = {}
	local function collect(query, received)
		local resultId = db.storeQuery(query)
		if resultId then
			repeat
				entries[#entries + 1] = {
					received = received,
					accountId = Result.getNumber(resultId, "other_account_id"),
					inviterName = Result.getString(resultId, "inviter_name"),
					date = Result.getNumber(resultId, "created_at"),
				}
			until not Result.next(resultId)
			Result.free(resultId)
		end
	end
	collect(string.format("SELECT `i`.`inviter_account_id` AS `other_account_id`, `p`.`name` AS `inviter_name`, `i`.`created_at` FROM `account_friend_invites` `i` " .. "JOIN `players` `p` ON `p`.`id` = `i`.`inviter_player_id` WHERE `i`.`invitee_account_id` = %d", accountId), true)
	collect(string.format("SELECT `i`.`invitee_account_id` AS `other_account_id`, `p`.`name` AS `inviter_name`, `i`.`created_at` FROM `account_friend_invites` `i` " .. "JOIN `players` `p` ON `p`.`id` = `i`.`inviter_player_id` WHERE `i`.`inviter_account_id` = %d", accountId), false)

	local msg = newMessage(FriendSystem.DataType.InviteList)
	local list = {}
	for _, entry in ipairs(entries) do
		local main = FriendSystem.getMainCharacter(entry.accountId)
		if main then
			entry.name = main.name
			list[#list + 1] = entry
		end
	end
	msg:addU16(#list)
	for _, entry in ipairs(list) do
		-- ASSUMED(15.40): the bool (+0x2c) splits received (1) and sent (0) invitations
		msg:addByte(boolByte(entry.received))
		msg:addU32(entry.accountId)
		msg:addString(entry.name)
		msg:addString("") -- ASSUMED(15.40): title of the main character (see addFriendCharacter)
		msg:addString(entry.inviterName)
		msg:addU32(entry.date)
	end
	sendMessage(player, msg)
end

-- 15.40 (client.exe): u16 n x {u32 account, string16 main character, u32 date}
function FriendSystem.sendBlacklist(player)
	local entries = {}
	local resultId = db.storeQuery(string.format("SELECT `blocked_account_id`, `created_at` FROM `account_friend_blacklist` WHERE `account_id` = %d", player:getAccountId()))
	if resultId then
		repeat
			entries[#entries + 1] = {
				accountId = Result.getNumber(resultId, "blocked_account_id"),
				date = Result.getNumber(resultId, "created_at"),
			}
		until not Result.next(resultId)
		Result.free(resultId)
	end

	local list = {}
	for _, entry in ipairs(entries) do
		local main = FriendSystem.getMainCharacter(entry.accountId)
		entry.name = main and main.name or ""
		list[#list + 1] = entry
	end

	local msg = newMessage(FriendSystem.DataType.Blacklist)
	msg:addU16(#list)
	for _, entry in ipairs(list) do
		msg:addU32(entry.accountId)
		msg:addString(entry.name)
		msg:addU32(entry.date)
	end
	sendMessage(player, msg)
end

-- 15.40 (client.exe): u8 n x FriendBadgeEntry {u32 id, string16 name, string16 description, bool unlocked, bool visible}
function FriendSystem.sendBadgeList(player)
	local accountId = player:getAccountId()
	local unlocked = FriendSystem.getUnlockedBadges(accountId)
	local hidden = FriendSystem.getHiddenBadges(accountId)
	local msg = newMessage(FriendSystem.DataType.BadgeList)
	msg:addByte(#FriendSystem.Badges)
	for _, entry in ipairs(FriendSystem.Badges) do
		msg:addU32(entry.id)
		msg:addString(entry.name)
		msg:addString(entry.description)
		msg:addByte(boolByte(unlocked[entry.id]))
		msg:addByte(boolByte(unlocked[entry.id] and not hidden[entry.id]))
	end
	sendMessage(player, msg)
end

-- 15.40 (client.exe): u8 n x FriendSettingsEntry {u8 group, bool character info, bool account info, bool inspect}
function FriendSystem.sendSettings(player)
	local settings = FriendSystem.getSettings(player:getAccountId())
	local msg = newMessage(FriendSystem.DataType.Settings)
	msg:addByte(#SettingsOrder)
	for _, group in ipairs(SettingsOrder) do
		local setting = settings[group]
		msg:addByte(group)
		msg:addByte(boolByte(setting.showCharacterInfo))
		msg:addByte(boolByte(setting.showAccountInfo))
		msg:addByte(boolByte(setting.allowInspect))
	end
	sendMessage(player, msg)
end

-- 15.40 (client.exe): FriendAccountSearchResults
function FriendSystem.sendAccountSearch(player, name)
	local found = nil
	local resultId = db.storeQuery(string.format("SELECT `id`, `account_id` FROM `players` WHERE `name` = %s AND `deletion` = 0", db.escapeString(name)))
	if resultId then
		found = { id = Result.getNumber(resultId, "id"), accountId = Result.getNumber(resultId, "account_id") }
		Result.free(resultId)
	end
	if not found then
		FriendSystem.sendError(player, FriendSystem.Error.AccountSearchNoResults)
		return
	end

	local characters = FriendSystem.getCharacters(found.accountId, true)
	local searched, hideAccount = nil, false
	for _, character in ipairs(characters) do
		if character.id == found.id then
			searched = character
		end
	end
	-- a hidden character (website) does not show its account
	if not searched or searched.isHidden then
		FriendSystem.sendError(player, FriendSystem.Error.AccountSearchNoResults)
		return
	end
	if characterOptionsExist() then
		hideAccount = exists(string.format("SELECT 1 FROM `character_options` WHERE `player_id` = %d AND `hide_account` = 1", found.id))
	end

	local viewerId = player:getAccountId()
	local ownAccount = viewerId == found.accountId
	local access = FriendSystem.getAccess(found.accountId, viewerId)
	local showAccountInfo = ownAccount or (access.showAccountInfo and not hideAccount)
	local showCharacterInfo = ownAccount or (access.showCharacterInfo and not hideAccount)

	-- without "Show Character Info" only the main character and the searched one are listed
	-- ASSUMED(15.40): which characters the official server leaves out
	local list = {}
	for _, character in ipairs(characters) do
		if not character.isHidden and (showCharacterInfo or character.isMain or character.id == found.id) then
			list[#list + 1] = character
		end
	end

	local msg = newMessage(FriendSystem.DataType.AccountSearch)
	msg:addU32(found.accountId)
	-- ASSUMED(15.40): order of the bools +0x43 isFriendOrInvited, +0x44 isOnBlacklist, +0x40 showAccountInfo
	local friendOrInvited = FriendSystem.areFriends(viewerId, found.accountId) or FriendSystem.hasInvite(viewerId, found.accountId) or FriendSystem.hasInvite(found.accountId, viewerId)
	msg:addByte(boolByte(friendOrInvited))
	msg:addByte(boolByte(FriendSystem.isBlacklisted(viewerId, found.accountId)))
	msg:addByte(boolByte(showAccountInfo))
	if showAccountInfo then
		-- hidden characters (website) do not reveal their activity
		local isOnline, lastLogin = false, 0
		for _, character in ipairs(characters) do
			if not character.isHidden then
				isOnline = isOnline or character.isOnline == true
				lastLogin = math.max(lastLogin, character.lastLogin or 0)
			end
		end
		local loyaltyTitle = ""
		local onlineOfAccount = onlinePlayersOfAccount(found.accountId)
		if onlineOfAccount[1] then
			loyaltyTitle = onlineOfAccount[1]:getLoyaltyTitle() or ""
		end
		-- ASSUMED(15.40): +0x41 isOnline, +0x4c last game login (unix time), +0x42 isPremium
		msg:addByte(boolByte(isOnline))
		msg:addU32(lastLogin)
		msg:addByte(boolByte(isPremiumAccount(found.accountId)))
		msg:addString(loyaltyTitle)

		local unlocked = FriendSystem.getUnlockedBadges(found.accountId)
		local hidden = FriendSystem.getHiddenBadges(found.accountId)
		local shown = {}
		for _, entry in ipairs(FriendSystem.Badges) do
			if unlocked[entry.id] and not hidden[entry.id] then
				shown[#shown + 1] = entry
			end
		end
		msg:addByte(#shown)
		for _, entry in ipairs(shown) do
			msg:addU32(entry.id)
			msg:addString(entry.name)
		end
	end

	msg:addByte(math.min(#list, 0xFF))
	for index, character in ipairs(list) do
		if index > 0xFF then
			break
		end
		giveCharacterInfo(player, found.accountId, character.id, {
			showCharacterInfo = showCharacterInfo,
			showAccountInfo = showAccountInfo,
			allowInspect = access.allowInspect,
		})
		msg:addU32(character.id)
		msg:addString(character.name)
		msg:addByte(boolByte(character.isMain))
		msg:addString("") -- ASSUMED(15.40): character title (see addFriendCharacter)
		msg:addString(vocationName(character.vocation))
		msg:addString(worldName())
		msg:addU16(math.min(character.level, 0xFFFF))
		msg:addByte(boolByte(character.isOnline))
		addOutfit(msg, character.outfit)
	end
	sendMessage(player, msg)
end

-- actions ------------------------------------------------------------------------

local function other(player, text)
	FriendSystem.sendError(player, FriendSystem.Error.Other, text)
end

local function validGroup(group)
	return group == Group.Contact or group == Group.Friend or group == Group.CloseFriend
end

function FriendSystem.sendInvite(player, targetId)
	local accountId = player:getAccountId()
	if targetId == accountId then
		return other(player, "You cannot invite your own account.")
	end
	if not FriendSystem.getMainCharacter(accountId) then
		return FriendSystem.sendError(player, FriendSystem.Error.NoMainCharacter)
	end
	if not FriendSystem.getMainCharacter(targetId) then
		return other(player, "Only accounts with a main character can be invited as friends.")
	end
	if FriendSystem.areFriends(accountId, targetId) then
		return other(player, "This account is already on your friend list.")
	end
	if FriendSystem.hasInvite(accountId, targetId) then
		return other(player, "You have already invited this account.")
	end
	if FriendSystem.hasInvite(targetId, accountId) then
		return other(player, "This account has already invited you. Accept the invitation instead.")
	end
	if FriendSystem.isBlacklisted(accountId, targetId) then
		return other(player, "Remove this account from your blacklist first.")
	end
	-- the target does not learn that it blocked the invitation: it is just not stored
	if not FriendSystem.isBlacklisted(targetId, accountId) then
		db.query(string.format("INSERT INTO `account_friend_invites` (`inviter_account_id`, `invitee_account_id`, `inviter_player_id`, `created_at`) VALUES (%d, %d, %d, %d)", accountId, targetId, player:getGuid(), os.time()))
		FriendSystem.sendNotice(targetId, FriendSystem.DataType.InviteNotice)
	end
	FriendSystem.sendInviteList(player)
end

function FriendSystem.acceptInvite(player, inviterId, group)
	local accountId = player:getAccountId()
	if not validGroup(group) then
		return other(player, "Invalid friend group.")
	end
	if not FriendSystem.hasInvite(inviterId, accountId) then
		return FriendSystem.sendInviteList(player)
	end
	local now = os.time()
	-- ASSUMED(15.40): the inviter's side starts in the "Friends" group
	db.query(string.format("INSERT INTO `account_friends` (`account_id`, `friend_account_id`, `friend_group`, `created_at`) VALUES (%d, %d, %d, %d) ON DUPLICATE KEY UPDATE `friend_group` = VALUES(`friend_group`)", accountId, inviterId, group, now))
	db.query(string.format("INSERT IGNORE INTO `account_friends` (`account_id`, `friend_account_id`, `friend_group`, `created_at`) VALUES (%d, %d, %d, %d)", inviterId, accountId, Group.Friend, now))
	db.query(string.format("DELETE FROM `account_friend_invites` WHERE (`inviter_account_id` = %d AND `invitee_account_id` = %d) OR (`inviter_account_id` = %d AND `invitee_account_id` = %d)", inviterId, accountId, accountId, inviterId))
	FriendSystem.refreshInspection(accountId)
	FriendSystem.refreshInspection(inviterId)
	FriendSystem.sendNotice(inviterId, FriendSystem.DataType.FriendshipNotice)
	FriendSystem.sendFriendList(player)
	FriendSystem.sendInviteList(player)
end

function FriendSystem.declineInvite(player, inviterId)
	db.query(string.format("DELETE FROM `account_friend_invites` WHERE `inviter_account_id` = %d AND `invitee_account_id` = %d", inviterId, player:getAccountId()))
	FriendSystem.sendInviteList(player)
end

function FriendSystem.cancelInvite(player, inviteeId)
	db.query(string.format("DELETE FROM `account_friend_invites` WHERE `inviter_account_id` = %d AND `invitee_account_id` = %d", player:getAccountId(), inviteeId))
	FriendSystem.sendInviteList(player)
end

function FriendSystem.addToBlacklist(player, targetId)
	local accountId = player:getAccountId()
	if targetId == accountId then
		return other(player, "You cannot add your own account to the blacklist.")
	end
	db.query(string.format("INSERT IGNORE INTO `account_friend_blacklist` (`account_id`, `blocked_account_id`, `created_at`) VALUES (%d, %d, %d)", accountId, targetId, os.time()))
	-- a blacklisted account may not invite: its pending invitation goes away
	db.query(string.format("DELETE FROM `account_friend_invites` WHERE `inviter_account_id` = %d AND `invitee_account_id` = %d", targetId, accountId))
	FriendSystem.sendInviteList(player)
	FriendSystem.sendBlacklist(player)
end

function FriendSystem.removeFromBlacklist(player, targetId)
	db.query(string.format("DELETE FROM `account_friend_blacklist` WHERE `account_id` = %d AND `blocked_account_id` = %d", player:getAccountId(), targetId))
	FriendSystem.sendBlacklist(player)
end

function FriendSystem.removeFriend(player, friendId)
	local accountId = player:getAccountId()
	db.query(string.format("DELETE FROM `account_friends` WHERE (`account_id` = %d AND `friend_account_id` = %d) OR (`account_id` = %d AND `friend_account_id` = %d)", accountId, friendId, friendId, accountId))
	FriendSystem.refreshInspection(accountId)
	FriendSystem.refreshInspection(friendId)
	FriendSystem.sendFriendList(player)
end

function FriendSystem.changeFriendGroup(player, friendId, group)
	if not validGroup(group) then
		return other(player, "Invalid friend group.")
	end
	db.query(string.format("UPDATE `account_friends` SET `friend_group` = %d WHERE `account_id` = %d AND `friend_account_id` = %d", group, player:getAccountId(), friendId))
	FriendSystem.refreshInspection(player:getAccountId())
	FriendSystem.sendFriendList(player)
end

function FriendSystem.changeBadgeVisibility(player, badgeId, visible)
	local known = false
	for _, entry in ipairs(FriendSystem.Badges) do
		known = known or entry.id == badgeId
	end
	if not known then
		return
	end
	db.query(string.format("INSERT INTO `account_badge_visibility` (`account_id`, `badge_id`, `visible`) VALUES (%d, %d, %d) ON DUPLICATE KEY UPDATE `visible` = VALUES(`visible`)", player:getAccountId(), badgeId, boolByte(visible)))
	FriendSystem.sendBadgeList(player)
end

function FriendSystem.changeSetting(player, group, showCharacterInfo, showAccountInfo, allowInspect)
	if not DefaultSettings[group] then
		return
	end
	local insert = "INSERT INTO `account_friend_settings` (`account_id`, `friend_group`, `show_character_info`, `show_account_info`, `allow_inspect`) VALUES (%d, %d, %d, %d, %d) "
	local update = "ON DUPLICATE KEY UPDATE `show_character_info` = VALUES(`show_character_info`), `show_account_info` = VALUES(`show_account_info`), `allow_inspect` = VALUES(`allow_inspect`)"
	db.query(string.format(insert .. update, player:getAccountId(), group, boolByte(showCharacterInfo), boolByte(showAccountInfo), boolByte(allowInspect)))
	FriendSystem.refreshInspection(player:getAccountId())
	FriendSystem.sendSettings(player)
end

-- reads one 0x81 after its opcode, in the layout written by client.exe 140685d20, and runs it
function FriendSystem.parseAction(player, msg)
	local Action = FriendSystem.Action
	local action = msg:getByte()
	if action == Action.LoadFriendList then
		FriendSystem.sendFriendList(player)
	elseif action == Action.LoadInviteList then
		FriendSystem.sendInviteList(player)
	elseif action == Action.LoadBlacklist then
		FriendSystem.sendBlacklist(player)
	elseif action == Action.SendInvite then
		FriendSystem.sendInvite(player, msg:getU32())
	elseif action == Action.AcceptInvite then
		local accountId = msg:getU32()
		FriendSystem.acceptInvite(player, accountId, msg:getByte())
	elseif action == Action.DeclineInvite then
		FriendSystem.declineInvite(player, msg:getU32())
	elseif action == Action.CancelInvite then
		FriendSystem.cancelInvite(player, msg:getU32())
	elseif action == Action.AddToBlacklist then
		FriendSystem.addToBlacklist(player, msg:getU32())
	elseif action == Action.RemoveFromBlacklist then
		FriendSystem.removeFromBlacklist(player, msg:getU32())
	elseif action == Action.RemoveFriend then
		FriendSystem.removeFriend(player, msg:getU32())
	elseif action == Action.ChangeFriendGroup then
		local accountId = msg:getU32()
		FriendSystem.changeFriendGroup(player, accountId, msg:getByte())
	elseif action == Action.SearchAccount then
		FriendSystem.sendAccountSearch(player, msg:getString())
	elseif action == Action.LoadBadges then
		FriendSystem.sendBadgeList(player)
	elseif action == Action.ChangeBadgeVisibility then
		local badgeId = msg:getU32()
		FriendSystem.changeBadgeVisibility(player, badgeId, msg:getByte() ~= 0)
	elseif action == Action.SetCharacterTitle then
		-- 0 removes the title; the binding refuses a locked one and answers with the new 0xDA
		player:setCurrentTitle(msg:getByte())
	elseif action == Action.LoadSettings then
		FriendSystem.sendSettings(player)
	elseif action == Action.ChangeSetting then
		local group = msg:getByte()
		local showCharacterInfo = msg:getByte() ~= 0
		local showAccountInfo = msg:getByte() ~= 0
		local allowInspect = msg:getByte() ~= 0
		FriendSystem.changeSetting(player, group, showCharacterInfo, showAccountInfo, allowInspect)
	end
end
