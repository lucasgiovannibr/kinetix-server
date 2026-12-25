local onBossDeath = CreatureEvent("BossLeverOnDeath")

function onBossDeath.onDeath(creature)
	if not creature then
		return true
	end

	local name = creature:getName()
	local key = "boss." .. toKey(name)
	local zone = Zone(key)

	if not zone then
		return true
	end

	local bossLever = BossLever[name:lower()]
	if not bossLever then
		return true
	end

	if bossLever.difficulty then
		BossDifficulty.onBossDeath(creature)
	end

	if bossLever.timeoutEvent then
		stopEvent(bossLever.timeoutEvent)
		bossLever.timeoutEvent = nil
	end

	if bossLever.timeAfterKill > 0 then
		local title = name:lower():find("^the ") and name or "The " .. name
		zone:sendTextMessage(MESSAGE_EVENT_ADVANCE, title .. " has been defeated. You have " .. bossLever.timeAfterKill .. " seconds to leave the room.")
		bossLever.timeoutEvent = addEvent(function(zn)
			zn:refresh()
			zn:removePlayers()
		end, bossLever.timeAfterKill * 1000, zone)
	end
	onDeathForDamagingPlayers(creature, function(creature, player)
		player:takeScreenshot(SCREENSHOT_TYPE_BOSSDEFEATED)
	end)
	return true
end

onBossDeath:register()
