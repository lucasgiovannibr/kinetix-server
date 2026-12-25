local callback = EventCallback("AchievementRulesPlayerOnStorageUpdate")

function callback.playerOnStorageUpdate(player, key, value, oldValue, currentFrameTime)
	if player and value ~= oldValue then
		AchievementRules.onStorageUpdate(player, key)
	end
end

callback:register()
