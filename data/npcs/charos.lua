local internalNpcName = "Charos"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 0
npcConfig.walkRadius = 2

npcConfig.outfit = {
	lookType = 133,
	lookHead = 60,
	lookBody = 94,
	lookLegs = 114,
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

local config = {
	towns = {
		["venore"] = TOWNS_LIST.VENORE,
		["thais"] = TOWNS_LIST.THAIS,
		["kazordoon"] = TOWNS_LIST.KAZORDOON,
		["carlin"] = TOWNS_LIST.CARLIN,
		["ab'dendriel"] = TOWNS_LIST.AB_DENDRIEL,
		["liberty bay"] = TOWNS_LIST.LIBERTY_BAY,
		["port hope"] = TOWNS_LIST.PORT_HOPE,
		["ankrahmun"] = TOWNS_LIST.ANKRAHMUN,
		["darashia"] = TOWNS_LIST.DARASHIA,
		["edron"] = TOWNS_LIST.EDRON,
	},
}

local function greetCallback(npc, creature)
	local player = Player(creature)
	local playerId = player:getId()

	if player:getStorageValue(Storage.Quest.U9_80.AdventurersGuild.CharosTrav) > 6 then
		-- the travels are over, but he still gives the Discoverer outfit
		npcHandler:setMessage(
			MESSAGE_GREET,
			"Hello friend! I'm sorry but you are no longer eligible for my travelling services. \z
		If you are interested in discovering the world of Tibia, however, I can give you some information!"
		)
	else
		npcHandler:setMessage(
			MESSAGE_GREET,
			"Hello young friend! I can attune you to a city of your choice. \z
		If you step to the teleporter here you will not appear in the city you came from as usual, \z
		but the city of your choice. Is it what you wish?"
		)
	end
	return true
end

-- Discoverer outfit (Measuring Tibia Quest): dialogue of the official transcript (TibiaWiki)
local TOPIC_OUTFIT, TOPIC_EXPLANATION, TOPIC_AREAS = 10, 11, 12
local DISCOVERER_FEMALE, DISCOVERER_MALE = 1095, 1094

-- answer to "How many areas": fully discovered areas needed and addon given (0 = the outfit)
local rewards = {
	["ten"] = { areas = 10, addon = 0, text = "Very good! You gained the Discoverer outfit." },
	["fifteen"] = { areas = 15, addon = 1, text = "Very good! You gained the first addon to the Discoverer outfit." },
	["twenty"] = { areas = 20, addon = 2, text = "Very good! You gained the second addon to the Discoverer outfit.", achievement = "Measuring the World" },
}
rewards["10"], rewards["15"], rewards["20"] = rewards["ten"], rewards["fifteen"], rewards["twenty"]

-- the outfits as saved for the character: hasOutfit is also true for who can wear everything
local function ownsReward(player, addon)
	return player:kv():scoped("discoverer-outfit"):get(tostring(addon)) == true
end

local function giveReward(player, reward)
	for _, lookType in ipairs({ DISCOVERER_FEMALE, DISCOVERER_MALE }) do
		player:addOutfit(lookType)
		if reward.addon > 0 then
			player:addOutfitAddon(lookType, reward.addon)
		end
	end
	local owned = player:kv():scoped("discoverer-outfit")
	owned:set("0", true)
	owned:set(tostring(reward.addon), true)
	player:addAchievement("Widely Travelled")
	if reward.achievement then
		player:addAchievement(reward.achievement)
	end
end

local function outfitTalk(npc, player, message)
	local topic = npcHandler:getTopic(player:getId())
	if MsgContains(message, "outfit") then
		npcHandler:say("Are you interested in wearing our Discoverer outfit?", npc, player)
		npcHandler:setTopic(player:getId(), TOPIC_OUTFIT)
		return true
	end
	if topic == TOPIC_OUTFIT and MsgContains(message, "yes") then
		npcHandler:say({
			"I provide the outfit as well as two addons. For the outfit you need to fully discover ten areas of Tibia, for the first addon you have to discover fifteen. For the second addon you need to discover twenty areas. ...",
			"Are you interested in dressing like a real discoverer?",
		}, npc, player)
		npcHandler:setTopic(player:getId(), TOPIC_EXPLANATION)
		return true
	end
	if topic == TOPIC_EXPLANATION and MsgContains(message, "yes") then
		npcHandler:say("How many areas do you have fully discovered yet: ten, fifteen or twenty?", npc, player)
		npcHandler:setTopic(player:getId(), TOPIC_AREAS)
		return true
	end
	if topic == TOPIC_AREAS then
		local reward = rewards[message:lower():match("^%s*(.-)%s*$")]
		if reward then
			if ownsReward(player, reward.addon) then
				npcHandler:say("I'm sorry. But you already gained this outfit.", npc, player)
			elseif CyclopediaMap.getDiscoveredCount(player) < reward.areas then
				npcHandler:say("I'm sorry, that's not enough.", npc, player)
			else
				giveReward(player, reward)
				npcHandler:say(reward.text, npc, player)
			end
			npcHandler:setTopic(player:getId(), 0)
			return true
		end
	end
	if topic >= TOPIC_OUTFIT then
		npcHandler:setTopic(player:getId(), 0)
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

	if outfitTalk(npc, player, message) then
		return true
	end

	local travels = player:getStorageValue(Storage.Quest.U9_80.AdventurersGuild.CharosTrav)
	if travels > 6 then
		return true
	end

	if npcHandler:getTopic(playerId) == 0 then
		if MsgContains(message, "yes") then
			npcHandler:say("Fine. You have " .. -player:getStorageValue(Storage.Quest.U9_80.AdventurersGuild.CharosTrav) + 7 .. " \z
			attunements left. What is the new city of your choice? Thais, Carlin, Ab'Dendriel, Kazordoon, Venore, \z
			Ankrahmun, Edron, Darashia, Liberty Bay or Port Hope?", npc, creature)
			npcHandler:setTopic(playerId, 1)
		end
	elseif npcHandler:getTopic(playerId) == 1 then
		local cityTable = config.towns[message:lower()]
		if cityTable then
			player:setStorageValue(Storage.Quest.U9_80.AdventurersGuild.CharosTrav, player:getStorageValue(Storage.Quest.U9_80.AdventurersGuild.CharosTrav) + 1)
			player:setStorageValue(Storage.Quest.U9_80.AdventurersGuild.Stone, cityTable)
			npcHandler:say("Goodbye traveler!", npc, creature)
		else
			npcHandler:say("Sorry, I don't know about this place.", npc, creature)
		end
	end
	return true
end

npcHandler:setCallback(CALLBACK_SET_INTERACTION, onAddFocus)
npcHandler:setCallback(CALLBACK_REMOVE_INTERACTION, onReleaseFocus)
npcHandler:setCallback(CALLBACK_GREET, greetCallback)
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
-- Dialogue keywords the NPC answers on the official server
keywordHandler:addKeyword({ "anything else" }, StdModule.say, { npcHandler = npcHandler, text = "Sorry, I don't know about this place." })
keywordHandler:addKeyword({ "first dragon" }, StdModule.say, { npcHandler = npcHandler, text = "I heard he now lives at the dragon cemetery." })
keywordHandler:addKeyword({ "discovering" }, StdModule.say, {
	npcHandler = npcHandler,
	text = {
		"We are currently working on a huge and very ambitious project: We try to chart the world of Tibia! I know what you might think: Are there so many undiscovered places on this world? And the answer is: Yes! ...",
		"There are many secret, hidden or hardly accessible places and sites. We want to create a detailed and accurate map of our world - and we are searching for assistance concerning this project. ...",
		"So, if you want to discover Tibia's secrets, go out and discover our world, step by step and area by area. If you contribute to this project to a certain extent, you can gain the right to wear our Discoverer outfit.",
	},
})
keywordHandler:addKeyword({ "service" }, StdModule.say, { npcHandler = npcHandler, text = "I can attune you to a city of your choice. If you step to the teleporter here you will not appear in the city you came from as usual, but the city of your choice. Is it what you wish?" })
keywordHandler:addKeyword({ "area" }, StdModule.say, { npcHandler = npcHandler, text = "As an area we regard larger regions surrounding - for example - the big cities of Tibia. The Kazordoon mountains would be such an area as well as the Venorean swamps or the island of Oramond." })
keywordHandler:addKeyword({ "map" }, StdModule.say, {
	npcHandler = npcHandler,
	text = {
		"We are currently working on a huge and very ambitious project: We try to chart the world of Tibia! I know what you might think: Are there so many undiscovered places on this world? And the answer is: Yes! ...",
		"There are many secret, hidden or hardly accessible places and sites. We want to create a detailed and accurate map of our world - and we are searching for assistance concerning this project. ...",
		"So, if you want to discover Tibia's secrets, go out and discover our world, step by step and area by area. If you contribute to this project to a certain extent, you can gain the right to wear our Discoverer outfit.",
	},
})

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
