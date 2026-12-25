local internalNpcName = "Hoaxette"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 6

-- ASSUMED(15.40): the sources do not show her clothes
npcConfig.outfit = {
	lookType = 270,
	lookHead = 94,
	lookBody = 77,
	lookLegs = 79,
	lookFeet = 80,
	lookAddons = 3,
}

npcConfig.flags = {
	floorchange = false,
	profession = "trader",
}
npcConfig.speechBubble = SPEECHBUBBLE_TRADE

npcConfig.voices = {
	interval = 15000,
	chance = 50,
	{ text = "It's the prank month! Yeehaw!" },
	{ text = "Got all six parts of a jester doll? Bring them to me!" },
	{ text = "Surprise your friends with my... funny stuff... Ehehe..." },
}

npcConfig.shop = {
	{ itemName = "present", clientId = 906, buy = 199 },
	{ itemName = "spellwand", clientId = 651, buy = 299 },
	{ itemName = "yellow pillow", clientId = 2397, buy = 299 },
}
-- On buy npc shop message
npcType.onBuyItem = function(npc, player, itemId, subType, amount, ignore, inBackpacks, totalCost)
	npc:sellItem(player, itemId, amount, subType, 0, ignore, inBackpacks)
end
-- On sell npc shop message
npcType.onSellItem = function(npc, player, itemId, subtype, amount, ignore, name, totalCost)
	player:sendTextMessage(MESSAGE_TRADE, string.format("Sold %ix %s for %i gold.", amount, name, totalCost))
end
-- On check npc shop message (look item)
npcType.onCheckItem = function(npc, player, clientId, subType) end

local keywordHandler, npcHandler = PieceOfCake.setupNpc(npcType)

local DOLL = 8778
local DOLL_PARTS = { 8779, 8780, 8781, 8782, 8783, 8784 }

local function assembleDoll(player)
	for _, part in ipairs(DOLL_PARTS) do
		if player:getItemCount(part) == 0 then
			return false
		end
	end
	for _, part in ipairs(DOLL_PARTS) do
		player:removeItem(part, 1)
	end
	player:addItem(DOLL, 1)
	return true
end

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	local playerId = player:getId()
	if MsgContains(message, "jester") or MsgContains(message, "doll") then
		npcHandler:say("Oh! <giggles> Have you found all six parts of a jester doll and would like me to assemble them?", npc, creature)
		npcHandler:setTopic(playerId, 1)
	elseif npcHandler:getTopic(playerId) == 1 then
		if MsgContains(message, "yes") then
			npcHandler:say(assembleDoll(player) and "Goodie! Here you are! <giggles>" or "You don't have all six body parts!", npc, creature)
		else
			npcHandler:say("Well, owning the parts of a doll can be just as fun.", npc, creature)
		end
		npcHandler:setTopic(playerId, 0)
	end
	return true
end

local function answer(words, text)
	for _, word in ipairs(words) do
		keywordHandler:addKeyword({ word }, StdModule.say, { npcHandler = npcHandler, text = text })
	end
end

-- The topics are the ones of her transcript, with shorter lines
answer({ "name" }, "I'm Hoaxette, the lovely, the inimitable, the hilarious!")
answer({ "job", "friend" }, "I enrich lives with small trinkets of fun and joy. Ask me about my {goods}.")
answer({ "goods", "stuff", "offer", "equipment", "ware", "prank", "joke" }, "I sell special {spellwands}, super soft {pillows} and {presents} with a funny effect. Just ask me for a {trade}.")
answer({ "spellwand" }, "It casts minor magic spells on your target. Ask me for a {trade} to get one.")
answer({ "pillow" }, "Super soft! Whoever steps on it will find out. Ask me for a {trade} to get one.")
answer({ "present" }, "A present that cannot be returned once it was opened. Ask me for a {trade} to get one.")
answer({ "explo" }, "<laughs> Did you like it? Oh, were you the victim? Then prank someone else!")
answer({ "frog" }, "A spellwand turned you into a frog? <giggles> I'm not sorry.")
answer({ "sheep" }, "That was not planned, but it is a funny side effect!")
answer({ "king" }, "Oh, I would love to prank him if he showed up here.")
answer({ "fun" }, "If you ask me, it should be prank time the whole year.")
answer({ "news" }, "I'm in town for the whole month!")

npcHandler:setMessage(MESSAGE_GREET, "Hiddeliho, |PLAYERNAME|!")
npcHandler:setMessage(MESSAGE_SENDTRADE, "Have fun with all my ... funny stuff.")
npcHandler:setMessage(MESSAGE_FAREWELL, "Bye |PLAYERNAME|, have fun pranking your friends!")
npcHandler:setMessage(MESSAGE_WALKAWAY, "Bye, have fun pranking your friends!")
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

npcType:register(npcConfig)
