local internalNpcName = "Paulette"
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
	lookType = 136,
	lookHead = 132,
	lookBody = 128,
	lookLegs = 109,
	lookFeet = 109,
	lookAddons = 0,
}

npcConfig.flags = {
	floorchange = false,
}

ColoursOfMagic.setupFan(npcType, npcConfig, {
	colour = "violet",
	name = internalNpcName,
	element = "power",
	others = "There are two other fans, a green one in Venore and an orange one in Carlin.",
})

npcType:register(npcConfig)
