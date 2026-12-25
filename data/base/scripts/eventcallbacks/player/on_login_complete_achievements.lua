local callback = EventCallback("AchievementRulesPlayerOnLoginComplete")

function callback.playerOnLoginComplete(player)
	AchievementRules.onLogin(player)
end

callback:register()
