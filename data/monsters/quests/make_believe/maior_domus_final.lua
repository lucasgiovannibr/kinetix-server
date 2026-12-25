-- Maior Domus (Final), sala 2 da luta de Phosphorus (Make Believe Quest, 15.30): mesma criatura da luta propria, sem loot nem
-- progresso na Bosstiary. ASSUMED(15.30): vida e ataques iguais aos da primeira forma, com menos vida.
local mType = Game.createMonsterType("Maior Domus", "Final")
local monster = {}

monster.description = "Maior Domus"
monster.experience = 0
monster.outfit = {
	lookType = 1959,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 2,
	lookMount = 0,
}

monster.health = 300000
monster.maxHealth = 300000
monster.race = "blood"
monster.corpse = 18126 -- ASSUMED(15.30): corpo de gladiador
monster.speed = 250 -- ASSUMED(15.30)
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
	staticAttackChance = 90,
	targetDistance = 1,
	runHealth = 0,
	healthHidden = false,
	isBlockable = false,
	canWalkOnEnergy = true,
	canWalkOnFire = true,
	canWalkOnPoison = true,
}

monster.light = {
	level = 0,
	color = 0,
}

monster.voices = {
	interval = 5000,
	chance = 10,
	{ text = "HIYAAHH!", yell = true },
	{ text = "WORTHLESS INTRUDER!", yell = true },
	{ text = "KISS MY HAMMER!", yell = true },
}

monster.loot = {}

-- ASSUMED(15.30): ataques nao publicados; boss de martelo (fala "KISS MY HAMMER!"), dano fisico na escala da Phosphorus.
monster.attacks = {
	{ name = "melee", interval = 2000, chance = 100, minDamage = -1500, maxDamage = -3600 },
	{ name = "combat", interval = 2000, chance = 20, type = COMBAT_PHYSICALDAMAGE, minDamage = -1800, maxDamage = -2800, radius = 3, effect = CONST_ME_GROUNDSHAKER, target = false },
	{ name = "combat", interval = 2000, chance = 15, type = COMBAT_PHYSICALDAMAGE, minDamage = -1500, maxDamage = -2400, range = 7, radius = 2, shootEffect = CONST_ANI_LARGEROCK, effect = CONST_ME_STONES, target = true },
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_FIREDAMAGE, minDamage = -1600, maxDamage = -2400, length = 5, spread = 2, effect = CONST_ME_FIREAREA, target = false },
}

monster.defenses = {
	defense = 140,
	armor = 140,
	mitigation = 2.53,
	{ name = "combat", interval = 3000, chance = 10, type = COMBAT_HEALING, minDamage = 1500, maxDamage = 3000, effect = CONST_ME_MAGIC_BLUE, target = false },
}

-- percent = 100 - dano recebido da wiki
monster.elements = {
	{ type = COMBAT_PHYSICALDAMAGE, percent = 30 },
	{ type = COMBAT_ENERGYDAMAGE, percent = 10 },
	{ type = COMBAT_EARTHDAMAGE, percent = 15 },
	{ type = COMBAT_FIREDAMAGE, percent = 25 },
	{ type = COMBAT_LIFEDRAIN, percent = 0 },
	{ type = COMBAT_MANADRAIN, percent = 0 },
	{ type = COMBAT_DROWNDAMAGE, percent = 0 },
	{ type = COMBAT_ICEDAMAGE, percent = 20 },
	{ type = COMBAT_HOLYDAMAGE, percent = 25 },
	{ type = COMBAT_DEATHDAMAGE, percent = 25 },
}

monster.immunities = {
	{ type = "paralyze", condition = true },
	{ type = "outfit", condition = false },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = false },
}

mType:register(monster)
