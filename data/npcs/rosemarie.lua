local internalNpcName = "Rosemarie"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 2

npcConfig.outfit = {
	lookType = 137,
	lookHead = 63,
	lookBody = 119,
	lookLegs = 102,
	lookFeet = 82,
	lookAddons = 3,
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

-- Five seeds and an empty flower pot for a planted one, as often as somebody wants. ASSUMED(15.40): her words
local SEEDS, EMPTY_POT = 647, 306

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	local playerId = player:getId()
	if MsgContains(message, "flower") or MsgContains(message, "seed") or MsgContains(message, "pot") then
		npcHandler:say("If you bring me five seeds and an empty flower pot, I will plant a beautiful flower for you. Do you have them with you?", npc, creature)
		npcHandler:setTopic(playerId, 1)
	elseif npcHandler:getTopic(playerId) == 1 then
		npcHandler:setTopic(playerId, 0)
		if not MsgContains(message, "yes") then
			npcHandler:say("Come back when you want one.", npc, creature)
		elseif player:getItemCount(SEEDS) < 5 or player:getItemCount(EMPTY_POT) < 1 then
			npcHandler:say("I need five seeds and an empty flower pot, dear.", npc, creature)
		else
			player:removeItem(SEEDS, 5)
			player:removeItem(EMPTY_POT, 1)
			player:addItem(FlowerPots.planted, 1)
			npcHandler:say("Here you are. Water it every day with a watering can, and you will see what grows in it!", npc, creature)
		end
	end
	return true
end
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:setMessage(MESSAGE_GREET, "Hello, |PLAYERNAME|. June is the month of the {flowers}!")
npcHandler:setMessage(MESSAGE_FAREWELL, "May your flowers bloom.")
npcHandler:setMessage(MESSAGE_WALKAWAY, "May your flowers bloom.")

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
