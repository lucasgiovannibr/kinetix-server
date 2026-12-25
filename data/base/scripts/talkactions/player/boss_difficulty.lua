-- !difficulty <boss>, <nivel>  : o lider escolhe a dificuldade antes de puxar a alavanca (teste, sem a janela oficial).
-- !difficulty <boss>           : mostra o nivel liberado e o recorde do personagem.
local difficulty = TalkAction("!difficulty")

function difficulty.onSay(player, words, param)
	local split = param:split(",")
	local bossName = split[1] and split[1]:trim():lower() or ""
	if bossName == "" then
		player:sendCancelMessage("Usage: !difficulty boss name, level")
		return true
	end
	local lever = BossLever[bossName]
	if not lever or not lever.difficulty then
		player:sendCancelMessage("This boss does not use the difficulty system.")
		return true
	end
	local raceId = MonsterType(bossName):raceId()
	local unlocked = BossDifficulty.getUnlocked(player, raceId)
	if not split[2] then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("%s: unlocked up to difficulty %d, best victory %d.", bossName, unlocked, BossDifficulty.getRecord(player, raceId)))
		return true
	end
	local requested = tonumber(split[2]:trim())
	if not requested then
		player:sendCancelMessage("The level must be a number.")
		return true
	end
	local applied = BossDifficulty.clampToCap(requested, unlocked)
	BossDifficulty.select(player, bossName, applied)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("Difficulty %d selected for %s (your cap is %d; the group cap is applied when the lever is pulled).", applied, bossName, unlocked))
	return true
end

difficulty:separator(" ")
difficulty:groupType("normal")
difficulty:register()
