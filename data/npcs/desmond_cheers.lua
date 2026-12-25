-- Anniversary Calendar (Winter Update 2026): opens the calendar and, from January 7 to 15, hands out the Anniversary Mounts.
-- He is created by scripts/world_changes/anniversary_calendar.lua only during the event.
-- ASSUMED(15.40): the outfit and the texts, which no source shows; the place (depot of Thais) is from the official news
local internalNpcName = "Desmond Cheers"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 1

npcConfig.outfit = {
	lookType = 128,
	lookHead = 77,
	lookBody = 94,
	lookLegs = 87,
	lookFeet = 114,
	lookAddons = 0,
}

npcConfig.flags = {
	floorchange = false,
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

local KIND_TOPIC = { horse = 1, spider = 2 }
local TOPIC_KIND = { "horse", "spider" }
local COLORS = { "red", "blue", "green", "pink", "yellow" }

local function sayMount(npc, creature, player, calendar)
	local window = calendar.mountWindow()
	local state, claims = calendar.mountState(player)
	if state == "chosen" then
		npcHandler:say("You already have your party animal. One for each adventurer!", npc, creature)
	elseif window == "over" then
		npcHandler:say("I am sorry, the party animals are gone for this year.", npc, creature)
	elseif state == "claims" then
		npcHandler:say(string.format("You have claimed %d of the %d rewards of the {calendar} you need for a party animal.", claims, calendar.config.requiredClaims), npc, creature)
	elseif window == "soon" then
		npcHandler:say("You have claimed enough rewards! Come back between January 7 and January 15 to choose your party animal.", npc, creature)
	else
		npcHandler:say("You have earned a true party animal! Would you like a {horse} or a {spider}?", npc, creature)
	end
end

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end
	local calendar = rawget(_G, "AnniversaryCalendar")
	if not calendar then
		return false
	end
	local playerId = player:getId()
	message = message:lower()

	if MsgContains(message, "calendar") then
		npcHandler:setTopic(playerId, 0)
		npcHandler:say("Here it is! One little present for each day.", npc, creature)
		calendar.send(player, true)
		return true
	end

	local ready = calendar.mountWindow() == "open" and calendar.mountState(player) == "ready"
	for kind, topic in pairs(KIND_TOPIC) do
		if MsgContains(message, kind) then
			if ready then
				npcHandler:setTopic(playerId, topic)
				npcHandler:say("A fine choice! Which colour should its party hat have: {" .. table.concat(COLORS, "}, {") .. "}?", npc, creature)
			else
				sayMount(npc, creature, player, calendar)
			end
			return true
		end
	end

	local kind = TOPIC_KIND[npcHandler:getTopic(playerId)]
	if kind then
		for _, color in ipairs(COLORS) do
			if MsgContains(message, color) then
				npcHandler:setTopic(playerId, 0)
				if calendar.giveMount(player, kind, color) then
					npcHandler:say("There you go. Let's get this party started!", npc, creature)
				else
					npcHandler:say("Something went wrong. Please ask me again for your {mount}.", npc, creature)
				end
				return true
			end
		end
	end

	if MsgContains(message, "mount") or MsgContains(message, "animal") then
		npcHandler:setTopic(playerId, 0)
		sayMount(npc, creature, player, calendar)
	end
	return true
end

npcHandler:setMessage(MESSAGE_GREET, "Cheers, |PLAYERNAME|! Are you here for the {calendar} or for your {mount}?")
npcHandler:setMessage(MESSAGE_FAREWELL, "Cheers!")
npcHandler:setMessage(MESSAGE_WALKAWAY, "Cheers!")
npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)
npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
