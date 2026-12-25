local callback = EventCallback("AchievementRulesPlayerOnKill")

function callback.playerOnKill(player, monster)
	if player and monster then
		AchievementRules.onKill(player, monster)
	end
end

callback:register()
