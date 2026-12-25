-- Called by Sugar Daddy, only runs around and does not fight.
-- ASSUMED(15.40): the hit points (reports say that the second tick of a fire field kills it), the outfit and the resistances.
local mType = Game.createMonsterType("Cheeky Sugar Cube")
local monster = {}

monster.description = "a cheeky sugar cube"
monster.experience = 0
monster.outfit = {
	lookType = 1753,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 0,
	lookMount = 0,
}

monster.health = 30
monster.maxHealth = 30
monster.race = "undead"
monster.corpse = 0
monster.speed = 240
monster.manaCost = 0

monster.changeTarget = {
	interval = 4000,
	chance = 20,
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
	canPushItems = false,
	canPushCreatures = false,
	staticAttackChance = 90,
	targetDistance = 1,
	runHealth = 30,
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
}

monster.loot = {}

monster.attacks = {}

monster.defenses = {
	defense = 0,
	armor = 0,
	{ name = "speed", interval = 2000, chance = 30, speedChange = 260, effect = CONST_ME_MAGIC_RED, target = false, duration = 4000 },
}

monster.elements = {}

monster.immunities = {
	{ type = "paralyze", condition = false },
	{ type = "outfit", condition = false },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = false },
}

mType:register(monster)
