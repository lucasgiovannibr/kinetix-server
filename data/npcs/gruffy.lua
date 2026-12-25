local internalNpcName = "Gruffy"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 1

-- ASSUMED(15.40): the sources do not show the clothes
npcConfig.outfit = {
	lookType = 160,
	lookHead = 96,
	lookBody = 97,
	lookLegs = 115,
	lookFeet = 115,
	lookAddons = 0,
}

npcConfig.flags = {
	floorchange = false,
	profession = "normal",
}
npcConfig.speechBubble = SPEECHBUBBLE_NORMAL

local keywordHandler = KeywordHandler:new()
local npcHandler = NpcHandler:new(keywordHandler)

npcType.onThink = function(npc, interval)
	npcHandler:onThink(npc, interval)
end

npcType.onAppear = function(npc, creature)
	npcHandler:onAppear(npc, creature)
end

npcType.onDisappear = function(npc, creature)
	npcHandler:onDisappear(npc, creature)
end

npcType.onMove = function(npc, creature, fromPosition, toPosition)
	npcHandler:onMove(npc, creature, fromPosition, toPosition)
end

npcType.onSay = function(npc, creature, type, message)
	npcHandler:onSay(npc, creature, type, message)
end

npcType.onCloseChannel = function(npc, creature)
	npcHandler:onCloseChannel(npc, creature)
end

-- ASSUMED(15.40): his words

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	local playerId = player:getId()
	if MsgContains(message, "thais") then
		npcHandler:say("Do you want to go back to Thais?", npc, creature)
		npcHandler:setTopic(playerId, 1)
	elseif MsgContains(message, "vat") or MsgContains(message, "help") or MsgContains(message, "berr") then
		npcHandler:say("Use your berries on the moulds in the north. When the vat is full, tread them! Sometimes it needs sugar from the east side or water from the fountains in the west. " .. Vintage.quest:progress() .. " of " .. Vintage.config.needed .. " vats are done.", npc, creature)
	elseif npcHandler:getTopic(playerId) == 1 then
		npcHandler:setTopic(playerId, 0)
		if MsgContains(message, "yes") then
			player:teleportTo(Vintage.config.thais)
			Vintage.config.thais:sendMagicEffect(CONST_ME_TELEPORT)
		else
			npcHandler:say("Back to work, then!", npc, creature)
		end
	end
	return true
end
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:setMessage(MESSAGE_GREET, "What? Oh, hello. Need {help} with the {vat}, or do you want to go back to {Thais}?")
npcHandler:setMessage(MESSAGE_FAREWELL, "Hmpf.")
npcHandler:setMessage(MESSAGE_WALKAWAY, "Hmpf.")

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
