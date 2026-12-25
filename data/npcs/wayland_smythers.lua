-- Wayland Smythers (Summer Update 2026): crafts the Stellar Moonsilver weapons. In the game he is in the Radiant Ascendancy (Venore),
-- which this map does not have, so he stands in the Thais temple. For one Stellar weapon he takes one Auric Moon Sigil and three
-- weapons of the same type, one of the Soul set, one of the Sanguine set and one of the Moonsilver set (the game asks for items
-- without tier; here the tier is not checked).
local internalNpcName = "Wayland Smythers"
local npcType = Game.createNpcType(internalNpcName)
local npcConfig = {}

npcConfig.name = internalNpcName
npcConfig.description = internalNpcName

npcConfig.health = 100
npcConfig.maxHealth = npcConfig.health
npcConfig.walkInterval = 2000
npcConfig.walkRadius = 2

npcConfig.outfit = {
	lookType = 133,
	lookHead = 78,
	lookBody = 39,
	lookLegs = 95,
	lookFeet = 114,
	lookAddons = 0,
}

npcConfig.flags = {
	floorchange = false,
}

npcConfig.voices = {
	interval = 15000,
	chance = 50,
	{ text = "Moonsilver needs a steady hand and a hot forge. Ask me to {craft} a Stellar weapon." },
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

local AURIC_MOON_SIGIL = 54480

-- keyword: the Moonsilver weapon, the Stellar one, and the Soul and Sanguine weapons of the same type
local recipes = {
	{ key = "epee", name = "epee", moonsilver = 53207, stellar = 53208, soul = 34082, sanguine = 43864, soulName = "soulcutter", sanguineName = "sanguine blade" },
	{ key = "claymore", name = "claymore", moonsilver = 53209, stellar = 53210, soul = 34083, sanguine = 43870, soulName = "soulshredder", sanguineName = "sanguine razor" },
	{ key = "axe", name = "axe", moonsilver = 53211, stellar = 53212, soul = 34084, sanguine = 43868, soulName = "soulbiter", sanguineName = "sanguine hatchet" },
	{ key = "chopper", name = "chopper", moonsilver = 53213, stellar = 53214, soul = 34085, sanguine = 43874, soulName = "souleater", sanguineName = "sanguine battleaxe" },
	{ key = "crusher", name = "crusher", moonsilver = 53215, stellar = 53216, soul = 34086, sanguine = 43866, soulName = "soulcrusher", sanguineName = "sanguine cudgel" },
	{ key = "mace", name = "mace", moonsilver = 53217, stellar = 53218, soul = 34087, sanguine = 43872, soulName = "soulmaimer", sanguineName = "sanguine bludgeon" },
	{ key = "channeler", name = "channeler", moonsilver = 53219, stellar = 53220, soul = 34090, sanguine = 43882, soulName = "soultainter", sanguineName = "sanguine coil" },
	{ key = "sceptre", name = "sceptre", moonsilver = 53221, stellar = 53222, soul = 34091, sanguine = 43885, soulName = "soulhexer", sanguineName = "sanguine rod" },
	{ key = "katar", name = "katar", moonsilver = 53223, stellar = 53224, soul = 50159, sanguine = 50157, soulName = "soulkamas", sanguineName = "sanguine claws" },
	{ key = "bow", name = "bow", moonsilver = 53225, stellar = 53226, soul = 34088, sanguine = 43877, soulName = "soulbleeder", sanguineName = "sanguine bow" },
	{ key = "crossbow", name = "crossbow", moonsilver = 53227, stellar = 53228, soul = 34089, sanguine = 43879, soulName = "soulpiercer", sanguineName = "sanguine crossbow" },
}

local function hasIngredients(player, recipe)
	return player:getItemCount(AURIC_MOON_SIGIL) >= 1 and player:getItemCount(recipe.soul) >= 1 and player:getItemCount(recipe.sanguine) >= 1 and player:getItemCount(recipe.moonsilver) >= 1
end

local weaponList = {}
for _, recipe in ipairs(recipes) do
	weaponList[#weaponList + 1] = "{" .. recipe.key .. "}"
end

local craftKeyword = keywordHandler:addKeyword({ "craft" }, StdModule.say, {
	npcHandler = npcHandler,
	text = "I can craft a Stellar Moonsilver weapon for you. Tell me which one: " .. table.concat(weaponList, ", ") .. ".",
})

for _, recipe in ipairs(recipes) do
	local node = craftKeyword:addChildKeyword({ recipe.key }, StdModule.say, {
		npcHandler = npcHandler,
		text = string.format("For a Stellar Moonsilver %s I need one auric moon sigil, one %s, one %s and one moonsilver %s. Shall I craft it?", recipe.name, recipe.soulName, recipe.sanguineName, recipe.name),
	})
	node:addChildKeyword({ "yes" }, StdModule.say, {
		npcHandler = npcHandler,
		text = string.format("There it is, a Stellar Moonsilver %s. Wield it well!", recipe.name),
		reset = true,
	}, function(player)
		local stellarWeight = ItemType(recipe.stellar):getWeight()
		return hasIngredients(player, recipe) and player:getFreeCapacity() >= stellarWeight
	end, function(player)
		player:removeItem(AURIC_MOON_SIGIL, 1)
		player:removeItem(recipe.soul, 1)
		player:removeItem(recipe.sanguine, 1)
		player:removeItem(recipe.moonsilver, 1)
		player:addItem(recipe.stellar, 1)
	end)
	node:addChildKeyword({ "yes" }, StdModule.say, {
		npcHandler = npcHandler,
		text = "You do not have everything with you, or you cannot carry the result. Bring the sigil and the three weapons, and make room.",
		reset = true,
	})
	node:addChildKeyword({ "" }, StdModule.say, { npcHandler = npcHandler, text = "Then come back when you are ready.", reset = true })
end

keywordHandler:addKeyword({ "sigil" }, StdModule.say, { npcHandler = npcHandler, text = "The auric moon sigil is needed for every Stellar weapon. They say it only falls from the last form of Phosphorus." })
keywordHandler:addKeyword({ "job" }, StdModule.say, { npcHandler = npcHandler, text = "I am a smith of moonsilver. I can {craft} Stellar weapons." })
keywordHandler:addKeyword({ "name" }, StdModule.say, { npcHandler = npcHandler, text = "I am Wayland Smythers." })

npcHandler:setMessage(MESSAGE_GREET, "Greetings, |PLAYERNAME|. Looking for a Stellar Moonsilver weapon? I can {craft} one for you.")
npcHandler:setMessage(MESSAGE_FAREWELL, "Farewell, |PLAYERNAME|.")
npcHandler:setMessage(MESSAGE_WALKAWAY, "Farewell.")

npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)

npcType:register(npcConfig)
