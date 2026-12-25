local internalNpcName = "Minzy"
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
	lookType = 54,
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

-- Only her prices are known. ASSUMED(15.40): her words
local offer = {}

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	local playerId = player:getId()
	local config = Bewitched.config
	if npcHandler:getTopic(playerId) == 1 then
		npcHandler:setTopic(playerId, 0)
		local wanted = offer[playerId]
		if not MsgContains(message, "yes") or not wanted then
			npcHandler:say("As you like, dear.", npc, creature)
		elseif wanted.raven then
			npcHandler:say(Bewitched.buyRaven(player, wanted.raven, tonumber(os.date("%Y"))), npc, creature)
		else
			npcHandler:say(Bewitched.buyPotions(player, wanted.potion, wanted.amount), npc, creature)
		end
		return true
	end
	if MsgContains(message, "raven") then
		for colour in pairs(config.ravens) do
			if MsgContains(message, colour) then
				offer[playerId] = { raven = colour }
				npcHandler:say("Do you want to trade " .. config.ravenCost .. " favour points for a " .. colour .. " raven?", npc, creature)
				npcHandler:setTopic(playerId, 1)
				return true
			end
		end
		npcHandler:say("I have {white raven}s, {grey raven}s and {black raven}s for " .. config.ravenCost .. " favour points, one for you each year.", npc, creature)
		return true
	end
	for _, potion in ipairs(config.potions) do
		if MsgContains(message, potion[1]) then
			local amount = math.max(1, math.min(100, tonumber(message:match("%d+")) or 1))
			offer[playerId] = { potion = potion, amount = amount }
			npcHandler:say("Do you want to trade " .. potion[3] * amount .. " favour points for " .. amount .. " " .. potion[1] .. " potion" .. (amount > 1 and "s" or "") .. "?", npc, creature)
			npcHandler:setTopic(playerId, 1)
			return true
		end
	end
	if MsgContains(message, "potion") or MsgContains(message, "trade") then
		local names = {}
		for _, potion in ipairs(config.potions) do
			names[#names + 1] = potion[1] .. " (" .. potion[3] .. ")"
		end
		npcHandler:say("These are my potions and their price in favour points: " .. table.concat(names, ", ") .. ".", npc, creature)
	elseif MsgContains(message, "favour") then
		npcHandler:say("Your current favour is " .. Bewitched.getFavour(player) .. ". I trade it for {potions} and {ravens}.", npc, creature)
	elseif MsgContains(message, "ingredient") or MsgContains(message, "cauldron") or MsgContains(message, "help") then
		local phase = BewitchedActive and Bewitched.phase(os.time())
		if phase then
			npcHandler:say("The cauldron needs this now: " .. Bewitched.ingredient(phase)[2] .. ". It has " .. Bewitched.brewed(phase) .. " of " .. config.perPhase .. ". Lay them on the counters beside it, and put dry wood on the slide!", npc, creature)
		else
			npcHandler:say("The cauldron only boils at the summer solstice, dear.", npc, creature)
		end
	end
	return true
end
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:setMessage(MESSAGE_GREET, "Hello dear! Do you want to {help} us with the cauldron, or to trade your {favour}?")
npcHandler:setMessage(MESSAGE_FAREWELL, "Take care, dear.")
npcHandler:setMessage(MESSAGE_WALKAWAY, "Take care, dear.")

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
