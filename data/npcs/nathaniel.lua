local internalNpcName = "Nathaniel"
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
	lookHead = 97,
	lookBody = 101,
	lookLegs = 120,
	lookFeet = 120,
	lookAddons = 0,
}

npcConfig.flags = {
	floorchange = false,
}

ColoursOfMagic.setupFan(npcType, npcConfig, {
	colour = "green",
	name = internalNpcName,
	element = "nature",
	others = "There are two other fans, an orange one in Carlin and a violet one in Thais.",
})

npcType:register(npcConfig)
