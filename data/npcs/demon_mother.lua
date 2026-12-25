local internalNpcName = "Demon Mother"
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
	lookType = 35,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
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

-- ASSUMED(15.40): her words

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	local playerId = player:getId()
	if MsgContains(message, "return") or MsgContains(message, "pleased") or (MsgContains(message, "baby") and player:getItemCount(DemonsLullaby.PLEASED) > 0) then
		npcHandler:say(DemonsLullaby.returnBaby(player), npc, creature)
	elseif MsgContains(message, "baby") or MsgContains(message, "babies") then
		if DemonsLullaby.quest:getMark(player, "returned") > 0 or DemonsLullaby.quest:getMark(player, "taken") > 0 then
			npcHandler:say("You already have one of my babies in your care, or you had one this year.", npc, creature)
		else
			npcHandler:say("They cry and cry, and I am so tired! Will you take one of them and please it for me?", npc, creature)
			npcHandler:setTopic(playerId, 1)
		end
	elseif npcHandler:getTopic(playerId) == 1 then
		npcHandler:setTopic(playerId, 0)
		if not MsgContains(message, "yes") then
			npcHandler:say("Then go away before I lose my temper!", npc, creature)
		elseif DemonsLullaby.giveBaby(player) then
			npcHandler:say("Listen to it, then give it what it wants. Bring it back when it is {pleased}!", npc, creature)
		else
			npcHandler:say("You have no room for my baby!", npc, creature)
		end
	end
	return true
end
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:setMessage(MESSAGE_GREET, "Shhh! My {babies} are crying already!")
npcHandler:setMessage(MESSAGE_FAREWELL, "Quiet at last.")
npcHandler:setMessage(MESSAGE_WALKAWAY, "Quiet at last.")

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
