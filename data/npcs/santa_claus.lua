local internalNpcName = "Santa Claus"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 2

npcConfig.outfit = {
	lookType = 160,
	lookHead = 0,
	lookBody = 112,
	lookLegs = 93,
	lookFeet = 95,
}

npcConfig.flags = {
	floorchange = false,
	profession = "trader",
}
npcConfig.speechBubble = SPEECHBUBBLE_TRADE

local keywordHandler = KeywordHandler:new()
local npcHandler = NpcHandler:new(keywordHandler)

npcType.onAppear = function(npc, creature)
	npcHandler:onAppear(npc, creature)
end

npcType.onDisappear = function(npc, creature)
	npcHandler:onDisappear(npc, creature)
end

npcType.onCloseChannel = function(npc, creature)
	npcHandler:onCloseChannel(npc, creature)
end

npcType.onSay = function(npc, creature, type, message)
	npcHandler:onSay(npc, creature, type, message)
end

npcType.onThink = function(npc, interval)
	npcHandler:onThink(npc, interval)
end

local normalItems = {
	{ 7439, 7440, 7443 },
	{ 3599, 6507 },
	{ 3599, 6508 },
	{ 3599, 6506 },
	{ 3599, 2995 },
	{ 3599, 2992 },
	{ 3051, 3097, 3098 },
	{ 10310 },
	{ 3039 },
	{ 3036 },
}

local semiRareItems = {
	{ 3057 },
	{ 9040 },
	{ 9058 },
	{ 5080 },
}

local rareItems = {
	{ 2991 },
	{ 5919 },
	{ 6567 },
	{ 10338 },
	{ 10339 },
	{ 6566 },
	{ 2993 },
}

local veryRareItems = {
	{ 3570 },
	{ 3001 },
	{ 3553 },
	{ 9604 },
	{ 5804 },
}

-- ASSUMED(15.40): the chance of each list is not public
local function getReward()
	local random = math.random(100)
	local rewardTable = normalItems
	if random <= 2 then
		rewardTable = veryRareItems
	elseif random <= 10 then
		rewardTable = rareItems
	elseif random <= 30 then
		rewardTable = semiRareItems
	end
	return rewardTable[math.random(#rewardTable)]
end

local function creatureSayCallback(npc, creature, type, message)
	local player = Player(creature)
	if not player or not npcHandler:checkInteraction(npc, creature) then
		return false
	end

	if MsgContains(message, "blazebringer") then
		if player:hasMount(9) then
			npcHandler:say("You already ride the Blazebringer. Ho-Ho-Ho!", npc, creature)
		elseif Lightbearer.quest:isDone() and Lightbearer.countLit(player) == #Lightbearer.config.basins then
			player:addMount(9)
			npcHandler:say("You have lit all ten basins this year. The Blazebringer is yours!", npc, creature)
		else
			npcHandler:say("The Blazebringer only follows those who lit all ten basins of the lightbearers this year.", npc, creature)
		end
		return true
	end

	if MsgContains(message, "present") then
		-- one present for each character every year
		local store, year = player:kv():scoped("christmas"), tonumber(os.date("%Y"))
		if store:get("present") == year then
			npcHandler:say("You can't get other present.", npc, creature)
			return true
		end

		local present = Game.createItem(6510, 1)
		for _, itemId in ipairs(getReward()) do
			present:addItem(itemId, (itemId == 2992 or itemId == 3599) and 10 or 1)
		end
		if player:addItemEx(present) ~= RETURNVALUE_NOERROR then
			npcHandler:say("You have no room or capacity for my present. Come back when you can carry it!", npc, creature)
			return true
		end

		store:set("present", year)
		npcHandler:say("Merry Christmas!", npc, creature)
	end

	return true
end

npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, creatureSayCallback)

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

-- npcType registering the npcConfig table
npcType:register(npcConfig)
