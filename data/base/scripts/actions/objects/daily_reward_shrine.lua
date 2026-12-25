local dailyRewardShrine = Action()

function dailyRewardShrine.onUse(player, item, fromPosition, itemEx, toPosition)
	-- the shrine position lets the server accept a free claim made next to it
	DailyReward.loadDailyReward(player, 0, item:getPosition())
	return true
end

dailyRewardShrine:id(25720, 25721, 25722, 25723, 25802, 25803)
dailyRewardShrine:register()
