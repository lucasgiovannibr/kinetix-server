local startRaid = TalkAction("/raid")

function startRaid.onSay(player, words, param)
	-- create log
	logCommand(player, words, param)

	if param == "" then
		player:sendCancelMessage("Command param required.")
		return true
	end

	local returnValue = Game.startRaid(param)
	if returnValue ~= RETURNVALUE_NOERROR then
		player:sendTextMessage(MESSAGE_ADMINISTRATOR, Game.getReturnMessage(returnValue))
	else
		player:sendTextMessage(MESSAGE_ADMINISTRATOR, "Raid started.")
	end
	return true
end

startRaid:separator(" ")
startRaid:groupType("god")
startRaid:register()

local listRaid = TalkAction("/listraid")

local function whenItComes(raid)
	if raid.running then
		return "now"
	elseif not raid.startsIn then
		return "only when called"
	end
	return os.date("%Y-%m-%d %H:%M", os.time() + raid.startsIn)
end

-- "/listraid" tells about all, "/listraid thais" about those with that in the name.
function listRaid.onSay(player, words, param)
	-- create log
	logCommand(player, words, param)

	local lines = {}
	for _, raid in ipairs(Game.getRaids()) do
		if raid.name:lower():find(param:trim():lower(), 1, true) then
			lines[#lines + 1] = raid.name .. ": " .. whenItComes(raid)
		end
	end
	table.sort(lines)
	player:showTextDialog(2819, #lines > 0 and table.concat(lines, "\n") or "No such raid exists.")
	return true
end

listRaid:separator(" ")
listRaid:groupType("god")
listRaid:register()
