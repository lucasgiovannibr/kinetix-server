local mType = Game.createMonsterType("Pinata Dragon")
local monster = {}

monster.description = "a pinata dragon"
monster.experience = 50
monster.outfit = {
	lookTypeEx = 25062,
}

monster.health = 10000
monster.maxHealth = 10000
monster.race = "undead"
monster.corpse = 25063
monster.speed = 0
monster.manaCost = 0

monster.changeTarget = {
	interval = 2000,
	chance = 0,
}

monster.strategiesTarget = {
	nearest = 70,
	health = 10,
	damage = 10,
	random = 10,
}

monster.flags = {
	summonable = false,
	attackable = true,
	hostile = true,
	convinceable = false,
	pushable = false,
	rewardBoss = true,
	illusionable = false,
	canPushItems = false,
	canPushCreatures = false,
	staticAttackChance = 90,
	targetDistance = 1,
	runHealth = 15,
	healthHidden = false,
	isBlockable = false,
	canWalkOnEnergy = false,
	canWalkOnFire = false,
	canWalkOnPoison = false,
}

monster.light = {
	level = 0,
	color = 0,
}

monster.voices = {
	interval = 5000,
	chance = 10,
	{ text = "You can't have my treasures!", yell = false },
	{ text = "Hit me one more time!", yell = false },
	{ text = "Na Nana Naaa Naaa!", yell = false },
	{ text = "You'll never get my stuff!", yell = false },
	{ text = "Do you really want to hurt me?", yell = false },
	{ text = "Bring it on!", yell = false },
}

-- From the statistics of the wiki. ASSUMED(15.40): the chance of the last four, which are listed without a number
monster.loot = {
	{ id = 6569, chance = 100000, maxCount = 5 }, -- candy
	{ id = 30316, chance = 54000, maxCount = 2 }, -- surprise bag
	{ id = 3598, chance = 51000, maxCount = 9 }, -- cookie
	{ id = 30202, chance = 13800 }, -- winterberry liquor
	{ id = 30198, chance = 9500 }, -- meringue cake
	{ id = 6574, chance = 8400 }, -- bar of chocolate
	{ id = 30315, chance = 6800 }, -- pinata
	{ id = 24949, chance = 5300 }, -- costume bag (retro)
	{ id = 30197, chance = 4800 }, -- festive backpack
	{ id = 6279, chance = 3900 }, -- party cake
	{ id = 24402, chance = 3600 }, -- chocolatey dragon scale legs
	{ id = 24397, chance = 2200 }, -- Ferumbras' candy hat
	{ id = 2991, chance = 1300 }, -- doll
	{ id = 123, chance = 480 }, -- toy mouse
	{ id = 5791, chance = 360 }, -- stuffed dragon
	{ id = 30317, chance = 120 }, -- Ferumbras puppet
	{ id = 6576, chance = 100 }, -- fireworks rocket
	{ id = 6570, chance = 100 }, -- surprise bag (blue)
	{ id = 6571, chance = 100 }, -- surprise bag (red)
	{ id = 2995, chance = 100 }, -- piggy bank
}

monster.attacks = {
	{ name = "combat", interval = 2000, chance = 60, type = COMBAT_PHYSICALDAMAGE, minDamage = -6, maxDamage = -40, range = 7, shootEffect = CONST_ANI_CAKE, effect = CONST_ME_CAKE, target = true },
	{ name = "outfit", interval = 2000, chance = 8, range = 7, effect = CONST_ME_MAGIC_BLUE, target = true, duration = 6000, outfitMonster = "chicken" },
}

monster.defenses = {
	defense = 1,
	armor = 1,
	{ name = "combat", interval = 2000, chance = 30, type = COMBAT_HEALING, minDamage = 130, maxDamage = 170, effect = CONST_ME_MORTAREA, target = false },
}

monster.elements = {
	{ type = COMBAT_PHYSICALDAMAGE, percent = 0 },
	{ type = COMBAT_ENERGYDAMAGE, percent = 0 },
	{ type = COMBAT_EARTHDAMAGE, percent = 0 },
	{ type = COMBAT_FIREDAMAGE, percent = 0 },
	{ type = COMBAT_LIFEDRAIN, percent = 0 },
	{ type = COMBAT_MANADRAIN, percent = 0 },
	{ type = COMBAT_DROWNDAMAGE, percent = 0 },
	{ type = COMBAT_ICEDAMAGE, percent = 0 },
	{ type = COMBAT_HOLYDAMAGE, percent = 0 },
	{ type = COMBAT_DEATHDAMAGE, percent = 0 },
}

monster.immunities = {
	{ type = "paralyze", condition = true },
	{ type = "outfit", condition = false },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = false },
}

mType:register(monster)
