local mType = Game.createMonsterType("Grynch Clan Goblin")
local monster = {}

monster.description = "a grynch clan goblin"
monster.experience = 4
monster.outfit = {
	lookType = 61,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 0,
	lookMount = 0,
}

monster.raceId = 393
monster.Bestiary = {
	class = "Humanoid",
	race = BESTY_RACE_HUMANOID,
	toKill = 5,
	FirstUnlock = 2,
	SecondUnlock = 3,
	CharmsPoints = 10,
	Stars = 1,
	Occurrence = 3,
	Locations = "They do not have a set respawn spot. They are announced to be stealing presents from a \z
			random Tibian city and spawn in the aforetold city. \z
			There are two or three messages that appear on each raid and three massive spawns of goblins.",
}

monster.health = 80
monster.maxHealth = 80
monster.race = "blood"
monster.corpse = 6002
monster.speed = 100
monster.manaCost = 0

monster.changeTarget = {
	interval = 5000,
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
	hostile = false,
	convinceable = false,
	pushable = false,
	rewardBoss = false,
	illusionable = true,
	canPushItems = true,
	canPushCreatures = false,
	staticAttackChance = 0,
	targetDistance = 11,
	runHealth = 80,
	healthHidden = false,
	isBlockable = false,
	canWalkOnEnergy = true,
	canWalkOnFire = true,
	canWalkOnPoison = true,
	isPreyExclusive = true,
}

monster.light = {
	level = 0,
	color = 0,
}

monster.voices = {
	interval = 5000,
	chance = 10,
	{ text = "T'was not me hand in your pocket!", yell = false },
	{ text = "Look! Cool stuff in house. Let's get it!", yell = false },
	{ text = "Uhh! Nobody home! <chuckle>", yell = false },
	{ text = "Me just borrowed it!", yell = false },
	{ text = "Me no steal! Me found it!", yell = false },
	{ text = "Me had it for five minutes. It's family heirloom now!", yell = false },
	{ text = "Nice human won't hurt little, good goblin?", yell = false },
	{ text = "Gimmegimme!", yell = false },
	{ text = "Invite me in you lovely house plx!", yell = false },
	{ text = "Other Goblin stole it!", yell = false },
	{ text = "All presents mine!", yell = false },
	{ text = "Me got ugly ones purse", yell = false },
	{ text = "Free itans plz!", yell = false },
	{ text = "Not me! Not me!", yell = false },
	{ text = "Guys, help me here! Guys? Guys???", yell = false },
	{ text = "That only much dust in me pocket! Honest!", yell = false },
	{ text = "Can me have your stuff?", yell = false },
	{ text = "Halp, Big dumb one is after me!", yell = false },
	{ text = "Uh, So many shiny things!", yell = false },
	{ text = "Utani hur hur hur!", yell = false },
	{ text = "Mee? Stealing? Never!!!", yell = false },
	{ text = "Oh what fun it is to steal a one-horse open sleigh!", yell = false },
	{ text = "Must have it! Must have it!", yell = false },
	{ text = "Where me put me lockpick?", yell = false },
	{ text = "Catch me if you can!", yell = false },
}

-- chances of the loot statistics of TibiaWiki, about 25,000 goblins
monster.loot = {
	{ name = "gold coin", chance = 55250, maxCount = 16 },
	{ name = "christmas present bag", chance = 30020 },
	{ id = 2992, chance = 15040, maxCount = 3 }, -- snowball
	{ name = "red apple", chance = 10200, maxCount = 3 },
	{ name = "cookie", chance = 8000, maxCount = 5 },
	{ name = "orange", chance = 5090, maxCount = 2 },
	{ name = "lump of cake dough", chance = 4990 },
	{ name = "walnut", chance = 2050, maxCount = 4 },
	{ id = 3606, chance = 1050, maxCount = 2 }, -- egg
	{ name = "candy cane", chance = 970, maxCount = 3 },
	{ name = "snowman package", chance = 960 },
	{ name = "peanut", chance = 950, maxCount = 5 },
	{ name = "scarf", chance = 830 },
	{ name = "bat wing", chance = 640, maxCount = 3 },
	{ id = 2875, chance = 540 }, -- bottle
	{ name = "explorer brooch", chance = 470 },
	{ id = 3454, chance = 410 }, -- broom
	{ name = "chicken feather", chance = 400, maxCount = 3 },
	{ name = "gingerbreadman", chance = 400, maxCount = 2 },
	{ name = "honeycomb", chance = 390 },
	{ name = "cherry", chance = 330, maxCount = 4 },
	{ name = "blank rune", chance = 120 },
	{ id = 2983, chance = 120 }, -- flower bowl
	{ id = 2906, chance = 120 }, -- watch
	{ id = 5792, chance = 110 }, -- die
	{ id = 3047, chance = 110 }, -- magic light wand
	{ id = 2639, chance = 110 }, -- picture
	{ name = "cream cake", chance = 100 },
	{ name = "valentine's cake", chance = 100 },
	{ id = 2950, chance = 100 }, -- lute
	{ name = "scarab coin", chance = 100 },
	{ name = "orichalcum pearl", chance = 80 },
	{ id = 3003, chance = 80 }, -- rope
	{ id = 2392, chance = 80 }, -- small white pillow
	{ id = 3463, chance = 70 }, -- mirror
	{ name = "piggy bank", chance = 70 },
}

monster.attacks = {}

monster.defenses = {
	defense = 12,
	armor = 5,
	mitigation = 0.25,
	{ name = "speed", interval = 1000, chance = 15, speedChange = 500, effect = CONST_ME_MAGIC_RED, target = false, duration = 5000 },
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
	{ type = "paralyze", condition = false },
	{ type = "outfit", condition = false },
	{ type = "invisible", condition = false },
	{ type = "bleed", condition = false },
}

mType:register(monster)
