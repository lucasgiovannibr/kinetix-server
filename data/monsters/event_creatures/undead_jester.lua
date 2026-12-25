local mType = Game.createMonsterType("Undead Jester")
local monster = {}

monster.description = "an undead jester"
monster.experience = 5
monster.outfit = {
	lookType = 273,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 114,
	lookFeet = 0,
	lookAddons = 2,
	lookMount = 0,
}

monster.raceId = 388
monster.Bestiary = {
	class = "Undead",
	race = BESTY_RACE_UNDEAD,
	toKill = 5,
	FirstUnlock = 1,
	SecondUnlock = 2,
	CharmsPoints = 10,
	Stars = 0,
	Occurrence = 3,
	Locations = "Ab'Dendriel, Ankrahmun, Carlin, Darashia, Edron, Kazordoon, Liberty Bay, Port Hope, Svargrond, Thais, Venore and Yalahar, \z
		during the raids of April.",
}

monster.health = 355
monster.maxHealth = 355
monster.race = "undead"
monster.corpse = 18238
monster.speed = 112
monster.manaCost = 0

monster.changeTarget = {
	interval = 4000,
	chance = 10,
}

monster.strategiesTarget = {
	nearest = 100,
}

monster.flags = {
	summonable = false,
	attackable = true,
	hostile = true,
	convinceable = false,
	pushable = false,
	rewardBoss = false,
	illusionable = false,
	canPushItems = true,
	canPushCreatures = false,
	staticAttackChance = 90,
	targetDistance = 4,
	runHealth = 107,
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
	{ text = "Who's bad?", yell = false },
	{ text = "I have a cunning plan!", yell = false },
	{ text = "Resistance is futile! You will be amused!", yell = false },
	{ text = "Pull my finger!", yell = false },
	{ text = "Why did the chicken cross the road? TO KILL YOU!!!", yell = false },
	{ text = "I will teach you all to mock me!", yell = false },
	{ text = "He who laughs last, laughs best!", yell = false },
	{ text = "Th-Th-Th-That's all, folks!", yell = false },
	{ text = "A zathroth priest, a druid and a paladin walk into a bar ...", yell = false },
	{ text = "Haha!", yell = false },
	{ text = "Doh!", yell = false },
	{ text = "Zathroth made me do it!", yell = false },
	{ text = "And now for something completely different!", yell = false },
	{ text = "You think this is funny now?", yell = false },
	{ text = "Are we having fun yet?", yell = false },
	{ text = "Did I do that?", yell = false },
}

-- From the statistics of the wiki (337 samples). ASSUMED(15.40): that the four limbs of the doll share the 3.6% of their name, and
-- the chance of the red piece of cloth, which is listed without a number
monster.loot = {
	{ id = 3578, chance = 56000 }, -- fish
	{ id = 8853, chance = 39000 }, -- suspicious surprise bag
	{ id = 3081, chance = 4700 }, -- stone skin amulet
	{ id = 5914, chance = 2100 }, -- yellow piece of cloth
	{ id = 5912, chance = 1800 }, -- blue piece of cloth
	{ id = 7159, chance = 1800 }, -- green perch
	{ id = 5909, chance = 1200 }, -- white piece of cloth
	{ id = 8781, chance = 900 }, -- part of a jester doll (left arm)
	{ id = 8782, chance = 900 }, -- part of a jester doll (right arm)
	{ id = 8783, chance = 900 }, -- part of a jester doll (left leg)
	{ id = 8784, chance = 900 }, -- part of a jester doll (right leg)
	{ id = 8780, chance = 590 }, -- the torso of a jester doll
	{ id = 7158, chance = 590 }, -- rainbow trout
	{ id = 5910, chance = 300 }, -- green piece of cloth
	{ id = 5913, chance = 300 }, -- brown piece of cloth
	{ id = 901, chance = 300 }, -- marlin
	{ id = 8779, chance = 300 }, -- the head of a jester doll
	{ id = 5911, chance = 100 }, -- red piece of cloth
}

-- ASSUMED(15.40): the chance of each ability
monster.attacks = {
	{ name = "melee", interval = 2000, chance = 100, minDamage = 0, maxDamage = -3 },
	{ name = "drunk", interval = 2000, chance = 15, range = 7, shootEffect = CONST_ANI_CAKE, effect = CONST_ME_CAKE, target = true, duration = 20000 },
	{ name = "undead jester paralyze", interval = 2000, chance = 10, target = false },
	{ name = "undead jester summon", interval = 2000, chance = 10, target = false },
}

monster.defenses = {
	defense = 5,
	armor = 3,
	mitigation = 0.20,
	{ name = "combat", interval = 2000, chance = 15, type = COMBAT_HEALING, minDamage = 10, maxDamage = 30, effect = CONST_ME_GIFT_WRAPS, target = false },
	{ name = "invisible", interval = 2000, chance = 10, effect = CONST_ME_MORTAREA },
}

monster.elements = {
	{ type = COMBAT_PHYSICALDAMAGE, percent = 0 },
	{ type = COMBAT_ENERGYDAMAGE, percent = 10 },
	{ type = COMBAT_EARTHDAMAGE, percent = 100 },
	{ type = COMBAT_FIREDAMAGE, percent = 20 },
	{ type = COMBAT_LIFEDRAIN, percent = 0 },
	{ type = COMBAT_MANADRAIN, percent = 0 },
	{ type = COMBAT_DROWNDAMAGE, percent = 0 },
	{ type = COMBAT_ICEDAMAGE, percent = 30 },
	{ type = COMBAT_HOLYDAMAGE, percent = -20 },
	{ type = COMBAT_DEATHDAMAGE, percent = 100 },
}

monster.immunities = {
	{ type = "paralyze", condition = false },
	{ type = "outfit", condition = false },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = false },
}

mType:register(monster)
