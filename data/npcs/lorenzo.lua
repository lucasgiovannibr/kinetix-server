-- Lorenzo, assistente do Tibiadrome de Thais (TibiaWiki "Lorenzo" e "Emilio/Transcripts", lidas em 2026-12-08).
-- Informa drome level, nivel de inicio (baixa 5 a pedido) e drome points, e troca pontos pelos premios.
-- Criado no boot por data/scripts/systems/tibiadrome.lua; regras em data/libs/systems/tibiadrome.lua.
local internalNpcName = "Lorenzo"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 0
npcConfig.walkRadius = 0

-- ASSUMED(12.70): roupa do NPC nao conferida no oficial.
npcConfig.outfit = {
	lookType = 128,
	lookHead = 78,
	lookBody = 76,
	lookLegs = 58,
	lookFeet = 95,
	lookAddons = 0,
}

npcConfig.flags = {
	floorchange = false,
}

npcConfig.voices = {
	interval = 15000,
	chance = 50,
	{ text = "Drome fighters! You can trade your hard earned drome points here!" },
}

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

local TOPIC_LOWER = 1
local TOPIC_ITEM = 2

local pendingReward = {}

local function rewardList()
	local names = {}
	for _, reward in ipairs(Tibiadrome.SHOP) do
		names[#names + 1] = string.format("{%s} (%d)", reward.name, reward.price)
	end
	return table.concat(names, ", ")
end

local function findReward(message)
	local text = message:lower()
	local best
	for _, reward in ipairs(Tibiadrome.SHOP) do
		if text:find(reward.name, 1, true) and (not best or #reward.name > #best.name) then
			best = reward
		end
	end
	return best
end

local function alreadyOwned(player, reward)
	if reward.mountId then
		return player:hasMount(reward.mountId)
	end
	if reward.outfits then
		for _, lookType in ipairs(reward.outfits) do
			if player:hasOutfit(lookType) then
				return true
			end
		end
	end
	return false
end

local function deliver(player, reward)
	if reward.itemId then
		local inbox = player:getStoreInbox()
		local item = inbox and inbox:addItem(reward.itemId, 1)
		return item ~= nil
	end
	if reward.mountId then
		player:addMount(reward.mountId)
		return true
	end
	if reward.outfits then
		for _, lookType in ipairs(reward.outfits) do
			player:addOutfit(lookType)
		end
		return true
	end
	return false
end

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	local playerId = player:getId()

	if not npcHandler:checkInteraction(npc, creature) then
		return false
	end

	local topic = npcHandler:getTopic(playerId)

	if topic == TOPIC_LOWER and MsgContains(message, "yes") then
		local lowered, level = Tibiadrome.lowerStartLevel(player)
		if lowered then
			npcHandler:say(string.format("There you go! I lowered your starting level to %d. Do you want to lower it again by five?", level), npc, creature)
			npcHandler:setTopic(playerId, TOPIC_LOWER)
		else
			npcHandler:say("I can't lower your level any further!", npc, creature)
			npcHandler:setTopic(playerId, 0)
		end
		return true
	end

	if topic == TOPIC_ITEM and pendingReward[playerId] then
		local reward = pendingReward[playerId]
		pendingReward[playerId] = nil
		npcHandler:setTopic(playerId, 0)
		if not MsgContains(message, "yes") then
			npcHandler:say("Alright, take your time and ask me again once you made up your mind.", npc, creature)
			return true
		end
		if Tibiadrome.getPoints(player) < reward.price then
			npcHandler:say(string.format("For %d drome points the %s could be yours! As of now you amounted %d points.", reward.price, reward.name, Tibiadrome.getPoints(player)), npc, creature)
			return true
		end
		if alreadyOwned(player, reward) then
			npcHandler:say("You already have that.", npc, creature)
			return true
		end
		if not deliver(player, reward) then
			npcHandler:say("I can't hand that out to you right now.", npc, creature)
			return true
		end
		Tibiadrome.addPoints(player, -reward.price)
		npcHandler:say(string.format("Here you are! You have %d drome points left.", Tibiadrome.getPoints(player)), npc, creature)
		return true
	end

	if MsgContains(message, "starting level") then
		npcHandler:say(string.format("Your starting level for the current rotation will be %d. Do you want me to lower your starting level by five?", Tibiadrome.getStartLevel(player)), npc, creature)
		npcHandler:setTopic(playerId, TOPIC_LOWER)
	elseif MsgContains(message, "information") then
		npcHandler:say({
			"We keep a register of every fighter that comes through. If you want to know your personal drome {level}, {starting level} or {drome points} you came to the right place! ...",
			"If you want to know how all this works I have to ask you to refer to the leaderboard over there.",
		}, npc, creature)
	elseif MsgContains(message, "drome points") or MsgContains(message, "points") then
		npcHandler:say(string.format("You accumulated %d drome points.", Tibiadrome.getPoints(player)), npc, creature)
	elseif MsgContains(message, "level") then
		npcHandler:say(string.format("Your current drome level is %d.", Tibiadrome.getDromeLevel(player)), npc, creature)
	elseif MsgContains(message, "trade") then
		npcHandler:say("What do you want to exchange your points for? It's your choice! " .. rewardList(), npc, creature)
	elseif MsgContains(message, "phants") then
		npcHandler:say("They are our pride and joy. Take care of your {Phant} and it will make for a most trustworthy companion!", npc, creature)
	elseif MsgContains(message, "attires") then
		pendingReward[playerId] = findReward("lion of war")
		npcHandler:say("You're interested in the Lion of War attire? That would be a well-invested 12500 drome points. Sound good to you?", npc, creature)
		npcHandler:setTopic(playerId, TOPIC_ITEM)
	else
		local reward = findReward(message)
		if reward then
			pendingReward[playerId] = reward
			npcHandler:say(string.format("Do you want to exchange %d drome points for the %s?", reward.price, reward.name), npc, creature)
			npcHandler:setTopic(playerId, TOPIC_ITEM)
		end
	end
	return true
end

keywordHandler:addKeyword({ "name" }, StdModule.say, { npcHandler = npcHandler, text = "Name's Lorenzo!" })
keywordHandler:addKeyword({ "job" }, StdModule.say, { npcHandler = npcHandler, text = "I keep the register of the Tibiadrome fighters and trade drome points." })

npcHandler:setMessage(MESSAGE_GREET, "Hello, brave fighter! What can I do for you? Do you want {information}, to {trade} drome points or take a look at our famous {Phants} and {attires}?")
npcHandler:setMessage(MESSAGE_FAREWELL, "Good luck in the arena!")
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

npcType:register(npcConfig)
