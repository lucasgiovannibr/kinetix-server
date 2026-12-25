local onKill = EventCallback("TitleRulesPlayerOnKill")

function onKill.playerOnKill(player, monster)
	if player and monster then
		TitleRules.onKill(player, monster)
	end
end

onKill:register()

local onStorageUpdate = EventCallback("TitleRulesPlayerOnStorageUpdate")

function onStorageUpdate.playerOnStorageUpdate(player, key, value, oldValue, currentFrameTime)
	if player and value ~= oldValue then
		TitleRules.onStorageUpdate(player, key, value)
	end
end

onStorageUpdate:register()

local onLogin = EventCallback("TitleRulesPlayerOnLoginComplete")

function onLogin.playerOnLoginComplete(player)
	TitleRules.onLogin(player)
end

onLogin:register()
