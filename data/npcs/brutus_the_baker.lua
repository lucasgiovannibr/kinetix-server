local internalNpcName = "Brutus The Baker"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 2

-- ASSUMED(15.40): the sources do not show the clothes
npcConfig.outfit = {
	lookType = 128,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 114,
	lookAddons = 1,
}

npcConfig.flags = {
	floorchange = false,
}

npcConfig.voices = {
	interval = 15000,
	chance = 50,
	{ text = "I guess we made it this year!" },
}

local keywordHandler, npcHandler = PieceOfCake.setupNpc(npcType)

local function claim(npc, creature, player, kind, choice)
	local result = PieceOfCake.claim(player, kind, choice)
	local cupcake = kind == "cupcakes"
	if result == "ok" then
		npcHandler:say(cupcake and "Here it is. Enjoy your meal!" or "Here it is. Handle it with care.", npc, creature)
	elseif result == "mission" then
		npcHandler:say("I am sorry, but you did not earn your reward yet.", npc, creature)
	elseif result == "claimed" then
		npcHandler:say(cupcake and "Sorry, but you already got a cupcake this year." or "Sorry, but you already got a reward this year.", npc, creature)
	else
		npcHandler:say("You cannot carry it now.", npc, creature)
	end
end

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	for _, kind in ipairs({ "cupcakes", "rewards" }) do
		for choice in pairs(PieceOfCake.config[kind]) do
			if MsgContains(message, choice) then
				claim(npc, creature, player, kind, choice)
				return true
			end
		end
	end
	if MsgContains(message, "cupcake") then
		if PieceOfCake.countMachines(player) < #PieceOfCake.config.cities then
			npcHandler:say("I am sorry, but you did not earn your reward yet.", npc, creature)
		else
			npcHandler:say("You can have a {blueberry}, a {strawberry} or a {lemon} cupcake. Blueberries bring back your mana, strawberries heal your wounds and lemons steady your hand and sharpen your eyes. Which one do you want?", npc, creature)
		end
	end
	return true
end

local function answer(words, text)
	for _, word in ipairs(words) do
		keywordHandler:addKeyword({ word }, StdModule.say, { npcHandler = npcHandler, text = text })
	end
end

-- The topics are the ones of the transcript of the wiki, with shorter lines
answer({ "name" }, "I am Brutus. Brutus the baker, that is.")
answer({ "job" }, "I'm a member of the Magic Bakery Alliance. We further the knowledge of bakery for the benefit of mankind.")
answer({ "goal" }, "Year after year we try to {reclaim} a part of {Kullu}'s wisdom from Cake {Keep} Isle.")
answer({ "reclaim" }, "Now we are on his isle and can gather some of his secrets before it vanishes again. To experiment with them we need your {help}!")
answer({ "kullu" }, "A great mage and an even greater cook, with a very sweet tooth. He retreated from our world to study recipes and {spells}, and nobody knows what became of him.")
answer({ "spell" }, "His spells are highly sought after. He sold a few minor ones, and there are {rumours} about others.")
answer({ "rumour" }, "They say that one makes everything taste sweet, and another one refills a cup as long as there is something left in it.")
answer({ "keep" }, "He put his keep on an isle that he could take out of our world. But he never could protect it against cakes, so we thought of the {bridge}.")
answer({ "bridge" }, "Gingerbread boats did not work. What we take from the cake {golems} makes a bridge that holds.")
answer({ "golem" }, "Our first expedition nearly vanished with the isle. The spells of their escape left tunnels to their home cities, and the golems come through them. But they are our {chance}, too.")
answer({ "chance" }, "Slain golems give us sugary mortar. The raw cake material comes from golems that are lured alive into our extraction machines.")
answer({ "help", "mission" }, "Step on the cake base of the isle, then go to one of our machines in Thais, Carlin, Darashia, Liberty Bay and Edron. It extracts the cake mass that sticks to you. Come back to the isle before you go to the next one. Feed all five and I give you a special {reward}.")
answer({ "reward" }, "Even our failed experiments are good for something: furniture, storage and decoration. If you have fed all five machines I can hand you {one}.")
answer({ "one" }, "You have a choice of three rewards: a cake {cabinet}, a cake {backpack} or a cake {tapestry}. I also have a sweet and tasty {cupcake} for you.")

npcHandler:setMessage(MESSAGE_GREET, "Hi there |PLAYERNAME|. I guess you are here to assist me in my {job}!")
npcHandler:setMessage(MESSAGE_FAREWELL, "Good bye.")
npcHandler:setMessage(MESSAGE_WALKAWAY, "Good bye.")
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

npcType:register(npcConfig)
