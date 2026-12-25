local internalNpcName = "Lucius"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 2

npcConfig.outfit = {
	lookType = 325,
	lookHead = 76,
	lookBody = 79,
	lookLegs = 117,
	lookFeet = 114,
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

-- ASSUMED(15.40): his words, and that he leads to the hall of the lightbearers and back

local TOPIC_TORCH, TOPIC_EXPERIENCE, TOPIC_GOLD = 1, 2, 3

---@return boolean the message was about the midnight shards
local function tradeShards(npc, player, message)
	local playerId = player:getId()
	local topic = npcHandler:getTopic(playerId)
	if topic == TOPIC_EXPERIENCE or topic == TOPIC_GOLD then
		npcHandler:setTopic(playerId, 0)
		if not MsgContains(message, "yes") then
			npcHandler:say("As you wish.", npc, player)
		elseif topic == TOPIC_EXPERIENCE and Lightbearer.tradeForExperience(player, os.time()) then
			npcHandler:say("Here. May it light your way.", npc, player)
		elseif topic == TOPIC_GOLD and Lightbearer.tradeForGold(player) then
			npcHandler:say("Here is your gold.", npc, player)
		else
			npcHandler:say("You have no shards to trade.", npc, player)
		end
		return true
	end
	if MsgContains(message, "experience") then
		local shards, experience = Lightbearer.getExperienceOffer(player, os.time())
		if shards > 0 then
			npcHandler:say(string.format("Shall I take %d of your shards for %d experience points?", shards, experience), npc, player)
			npcHandler:setTopic(playerId, TOPIC_EXPERIENCE)
		else
			npcHandler:say(string.format("I share my experience when all the basins were kept burning, for %d midnight shards of each lightbearer a year.", Lightbearer.config.trade.limit), npc, player)
		end
		return true
	elseif MsgContains(message, "gold") then
		local shards = player:getItemCount(Lightbearer.config.shard)
		if shards > 0 then
			npcHandler:say(string.format("Shall I take your %d shards for %d gold coins?", shards, shards * Lightbearer.config.trade.gold), npc, player)
			npcHandler:setTopic(playerId, TOPIC_GOLD)
		else
			npcHandler:say("You have no midnight shards with you.", npc, player)
		end
		return true
	elseif MsgContains(message, "shard") then
		npcHandler:say("I can give you {gold} for your midnight shards or share some of my {experience} with you.", npc, player)
		return true
	end
	return false
end

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	local playerId = player:getId()
	local config, inHall = Lightbearer.config, npc:getPosition():isInRange(Lightbearer.config.hall.from, Lightbearer.config.hall.to)
	if tradeShards(npc, player, message) then
		return true
	elseif inHall then
		if MsgContains(message, "back") or MsgContains(message, "yalahar") then
			player:teleportTo(config.lucius)
			config.lucius:sendMagicEffect(CONST_ME_TELEPORT)
		end
	elseif MsgContains(message, "light") or MsgContains(message, "torch") then
		if not LightbearerActive then
			npcHandler:say("The veil between the worlds is safe for now.", npc, creature)
		elseif Lightbearer.hasFailed() then
			npcHandler:say("One of the basins has gone out. We have failed.", npc, creature)
		else
			npcHandler:say("Ten basins have to burn day and night to hold back the darkness. Will you be a lightbearer and take a magical torch?", npc, creature)
			npcHandler:setTopic(playerId, TOPIC_TORCH)
		end
	elseif MsgContains(message, "basin") then
		local names = {}
		for _, basin in ipairs(config.basins) do
			names[#names + 1] = basin.name
		end
		npcHandler:say("The basins burn in " .. table.concat(names, ", ") .. ".", npc, creature)
	elseif MsgContains(message, "reward") then
		if Lightbearer.canClaim(player, os.time()) then
			player:teleportTo(config.hall.entrance)
			config.hall.entrance:sendMagicEffect(CONST_ME_TELEPORT)
		else
			npcHandler:say("Rewards are for those who kept the {basins} burning, when everything is over.", npc, creature)
		end
	elseif npcHandler:getTopic(playerId) == TOPIC_TORCH then
		npcHandler:setTopic(playerId, 0)
		if not MsgContains(message, "yes") then
			npcHandler:say("May the light be with you anyway.", npc, creature)
		elseif player:getItemCount(config.torch) > 0 then
			npcHandler:say("You already have a torch. Use it on the {basins}!", npc, creature)
		elseif player:addItem(config.torch, 1, false) then
			npcHandler:say("Take this torch and use it on the {basins}. Beware, the darkness will try to stop you!", npc, creature)
		else
			npcHandler:say("You have no room for the torch.", npc, creature)
		end
	end
	return true
end
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:setMessage(MESSAGE_GREET, "Greetings, |PLAYERNAME|. Have you come to bear the {light}, for your {reward}, or to trade {shards}?")
npcHandler:setMessage(MESSAGE_FAREWELL, "May the light guide you.")
npcHandler:setMessage(MESSAGE_WALKAWAY, "May the light guide you.")

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
