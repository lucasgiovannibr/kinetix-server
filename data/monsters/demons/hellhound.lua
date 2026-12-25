local mType = Game.createMonsterType("Hellhound")
local monster = {}

monster.description = "a hellhound"
monster.experience = 5440
monster.outfit = {
	lookType = 240,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 0,
	lookMount = 0,
}

monster.raceId = 294
monster.Bestiary = {
	class = "Demon",
	race = BESTY_RACE_DEMON,
	toKill = 2500,
	FirstUnlock = 100,
	SecondUnlock = 1000,
	CharmsPoints = 50,
	Stars = 4,
	Occurrence = 0,
	Locations = "Pits of Inferno (Infernatil's Throneroom), The Inquisition Quest Area, Hellgorge, \z
	Roshamuul Prison, Chyllfroest, Oramond Dungeon, The Extension Site and Asura Vaults.",
}

monster.health = 7500
monster.maxHealth = 7500
monster.race = "blood"
monster.corpse = 6331
monster.speed = 180
monster.manaCost = 0

monster.changeTarget = {
	interval = 4000,
	chance = 10,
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
	rewardBoss = false,
	illusionable = false,
	canPushItems = true,
	canPushCreatures = true,
	staticAttackChance = 70,
	targetDistance = 1,
	runHealth = 0,
	healthHidden = false,
	isBlockable = false,
	canWalkOnEnergy = true,
	canWalkOnFire = true,
	canWalkOnPoison = true,
}

monster.light = {
	level = 3,
	color = 206,
}

monster.voices = {
	interval = 5000,
	chance = 10,
	{ text = "GROOOOWL!", yell = true },
}

monster.loot = {
	{ id = 7426, chance = 1760 }, -- amber staff
	{ id = 7368, chance = 22000, maxCount = 10 }, -- assassin star
	{ id = 3116, chance = 792 }, -- big bone
	{ id = 3027, chance = 8096, maxCount = 4 }, -- black pearl
	{ id = 16131, chance = 11000 }, -- blazing bone
	{ id = 6558, chance = 17600, maxCount = 2 }, -- flask of demonic blood
	{ id = 6499, chance = 17600 }, -- demonic essence
	{ id = 4871, chance = 352 }, -- explorer brooch
	{ id = 9636, chance = 8800 }, -- fiery heart
	{ id = 3280, chance = 6160 }, -- fire sword
	{ id = 3281, chance = 880 }, -- giant sword
	{ id = 9058, chance = 1320 }, -- gold ingot
	{ id = 238, chance = 26400, maxCount = 3 }, -- great mana potion
	{ id = 7642, chance = 17600 }, -- great spirit potion
	{ id = 3038, chance = 880 }, -- green gem
	{ id = 3582, chance = 26400, maxCount = 14 }, -- ham
	{ id = 5925, chance = 8800 }, -- hardened bone
	{ id = 9637, chance = 17600 }, -- hellhound slobber
	{ id = 3318, chance = 6600 }, -- knight axe
	{ id = 817, chance = 2640 }, -- magma amulet
	{ id = 818, chance = 1320 }, -- magma boots
	{ id = 826, chance = 704 }, -- magma coat
	{ id = 821, chance = 880 }, -- magma legs
	{ id = 827, chance = 792 }, -- magma monocle
	{ id = 7421, chance = 880 }, -- onyx flail
	{ id = 3035, chance = 88000, maxCount = 7 }, -- platinum coin
	{ id = 3039, chance = 3960 }, -- red gem
	{ id = 6553, chance = 880 }, -- ruthless axe
	{ id = 3032, chance = 8800, maxCount = 3 }, -- small emerald
	{ id = 3030, chance = 8800, maxCount = 3 }, -- small ruby
	{ id = 9057, chance = 8800, maxCount = 3 }, -- small topaz
	{ id = 5944, chance = 17600 }, -- soul orb
	{ id = 7643, chance = 14080 }, -- ultimate health potion
	{ id = 3071, chance = 6160 }, -- wand of inferno
	{ id = 3037, chance = 3960 }, -- yellow gem
	{ id = 5911, chance = 2640 }, -- red piece of cloth
	{ id = 5910, chance = 4400 }, -- green piece of cloth
	{ id = 5914, chance = 5280 }, -- yellow piece of cloth
}

monster.attacks = {
	{ name = "melee", interval = 2000, chance = 100, minDamage = 0, maxDamage = -520, condition = { type = CONDITION_POISON, totalDamage = 800, interval = 4000 } },
	{ name = "combat", interval = 2000, chance = 5, type = COMBAT_EARTHDAMAGE, minDamage = -300, maxDamage = -700, length = 8, spread = 3, effect = CONST_ME_CARNIPHILA, target = false },
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_DEATHDAMAGE, minDamage = -395, maxDamage = -498, range = 7, shootEffect = CONST_ANI_SUDDENDEATH, effect = CONST_ME_SMALLCLOUDS, target = false },
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_FIREDAMAGE, minDamage = -350, maxDamage = -660, length = 8, spread = 3, effect = CONST_ME_FIREAREA, target = false },
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_LIFEDRAIN, minDamage = -350, maxDamage = -976, length = 8, spread = 3, effect = CONST_ME_MAGIC_RED, target = false },
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_FIREDAMAGE, minDamage = -200, maxDamage = -403, radius = 1, effect = CONST_ME_HITBYFIRE, target = true },
	{ name = "combat", interval = 2000, chance = 5, type = COMBAT_EARTHDAMAGE, minDamage = -300, maxDamage = -549, range = 7, shootEffect = CONST_ANI_POISON, effect = CONST_ME_POISONAREA, target = false },
}

monster.defenses = {
	defense = 40,
	armor = 60,
	mitigation = 2.75,
	{ name = "speed", interval = 2000, chance = 15, speedChange = 320, effect = CONST_ME_MAGIC_RED, target = false, duration = 5000 },
	{ name = "combat", interval = 2000, chance = 20, type = COMBAT_HEALING, minDamage = 220, maxDamage = 425, effect = CONST_ME_MAGIC_BLUE, target = false },
}

monster.elements = {
	{ type = COMBAT_PHYSICALDAMAGE, percent = 0 },
	{ type = COMBAT_ENERGYDAMAGE, percent = 10 },
	{ type = COMBAT_EARTHDAMAGE, percent = 20 },
	{ type = COMBAT_FIREDAMAGE, percent = 100 },
	{ type = COMBAT_LIFEDRAIN, percent = 0 },
	{ type = COMBAT_MANADRAIN, percent = 0 },
	{ type = COMBAT_DROWNDAMAGE, percent = 0 },
	{ type = COMBAT_ICEDAMAGE, percent = -5 },
	{ type = COMBAT_HOLYDAMAGE, percent = -5 },
	{ type = COMBAT_DEATHDAMAGE, percent = 0 },
}

monster.immunities = {
	{ type = "paralyze", condition = true },
	{ type = "outfit", condition = true },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = false },
}

mType:register(monster)
