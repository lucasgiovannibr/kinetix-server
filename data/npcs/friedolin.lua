local internalNpcName = "Friedolin"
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
	lookHead = 78,
	lookBody = 77,
	lookLegs = 96,
	lookFeet = 115,
	lookAddons = 0,
}

npcConfig.flags = {
	floorchange = false,
}

ColoursOfMagic.setupFan(npcType, npcConfig, {
	colour = "orange",
	name = internalNpcName,
	element = "fun",
	others = "There are two other fans, a green one in Venore and a violet one in Thais.",
})

npcType:register(npcConfig)
