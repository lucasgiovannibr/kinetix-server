-- Titles (Cyclopedia) that depend on how something was done, and the score of the "Goshnar's Taint" highscore.
-- The others are checked in C++ when the character enters the game (player_title.cpp).
TitleRules = TitleRules or {}

TitleRules.CHALLENGER_OF_THE_IKS = 79

-- Highscore "Goshnar's Taint" (update 12.40): 1 point for each aspect and 10 for the last boss
TitleRules.GOSHNAR_COLUMN = "goshnar_taint"
TitleRules.goshnar = {
	["goshnar's malice"] = 1,
	["goshnar's hatred"] = 1,
	["goshnar's spite"] = 1,
	["goshnar's cruelty"] = 1,
	["goshnar's greed"] = 1,
	["goshnar's megalomania"] = 10,
}

-- "Challenged Ahau, guardian of Iksupan, in traditional Iks warrior attire"
TitleRules.iksAttire = {
	[CONST_SLOT_HEAD] = 40532, -- Broken Iks Headpiece
	[CONST_SLOT_ARMOR] = 40533, -- Broken Iks Cuirass
	[CONST_SLOT_LEGS] = 40531, -- Broken Iks Faulds
	[CONST_SLOT_FEET] = 40534, -- Broken Iks Sandals
}

-- [storage] = { id = title, value = value that finishes it }: set by the datapack that has the quests
TitleRules.quests = TitleRules.quests or {}

function TitleRules.setQuests(quests)
	TitleRules.quests = quests
end

local function wearsIksAttire(player)
	for slot, itemId in pairs(TitleRules.iksAttire) do
		local item = player:getSlotItem(slot)
		if not item or item:getId() ~= itemId then
			return false
		end
	end
	return true
end

function TitleRules.onKill(player, monster)
	if monster:getMaster() then
		return
	end
	local name = monster:getName():lower()
	local points = TitleRules.goshnar[name]
	if points then
		db.asyncQuery(string.format("UPDATE `players` SET `%s` = `%s` + %d WHERE `id` = %d", TitleRules.GOSHNAR_COLUMN, TitleRules.GOSHNAR_COLUMN, points, player:getGuid()))
	elseif name == "ahau" and wearsIksAttire(player) then
		player:addTitle(TitleRules.CHALLENGER_OF_THE_IKS)
	end
end

function TitleRules.onStorageUpdate(player, key, value)
	local quest = TitleRules.quests[key]
	if quest and value >= quest.value and not QuestBannersMuted then
		player:addTitle(quest.id)
	end
end

-- quests finished before these rules existed
function TitleRules.onLogin(player)
	for key, quest in pairs(TitleRules.quests) do
		if player:getStorageValue(key) >= quest.value then
			player:addTitle(quest.id)
		end
	end
end
