-- /bossdifficulty <player>, <boss>, <maior nivel vencido>  (teste: libera niveis sem lutar)
local set = TalkAction("/bossdifficulty")

function set.onSay(player, words, param)
	local split = param:split(",")
	local target = Player(split[1] and split[1]:trim() or "")
	local bossName = split[2] and split[2]:trim():lower()
	local level = tonumber(split[3] and split[3]:trim())
	if not target or not bossName or not level then
		player:sendCancelMessage("Usage: /bossdifficulty player, boss name, cleared level")
		return true
	end
	local mType = MonsterType(bossName)
	if not mType then
		player:sendCancelMessage("Boss not found.")
		return true
	end
	target:kv():scoped(BossDifficulty.KV_SCOPE):set("cleared." .. tostring(mType:raceId()), BossDifficulty.clampLevel(level))
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("%s now has difficulty %d unlocked on %s.", target:getName(), BossDifficulty.getUnlocked(target, mType:raceId()), bossName))
	return true
end

set:separator(" ")
set:groupType("god")
set:register()
