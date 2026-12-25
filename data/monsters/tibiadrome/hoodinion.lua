-- Tibiadrome (12.70). Vida base e papel: TibiaWiki "Tibiadrome" e "Hoodinion" (lidas em 2026-12-08).
-- A distancia, magias de area e picos de dano altos.
-- A vida e trocada na criacao: base * 1.039 ^ onda (Tibiadrome.monsterHealth); o dano cresce no
-- onHealthChange dos lutadores (data/libs/systems/tibiadrome.lua).
-- ASSUMED(12.70): looktype (1422-1426 sao os unicos ids livres do appearances logo depois do Phant 1417 e do Carnisylvan 1418-1419, tambem da 12.70), velocidade, defesa e valores dos ataques nao sao publicados; a TibiaWiki so
-- lista os elementos. Conferir o visual em jogo e ajustar.
local mType = Game.createMonsterType("Hoodinion")
local monster = {}

monster.description = "a hoodinion"
monster.experience = 0
monster.outfit = {
	lookType = 1423,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 0,
	lookMount = 0,
}

monster.health = 800
monster.maxHealth = 800
monster.race = "blood"
monster.corpse = 0
monster.speed = 200
monster.manaCost = 0

monster.changeTarget = {
	interval = 4000,
	chance = 15,
}

monster.strategiesTarget = {
	nearest = 70,
	damage = 30,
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
	targetDistance = 4,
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

monster.voices = {}

monster.loot = {}

monster.attacks = {
	{ name = "melee", interval = 2000, chance = 100, minDamage = 0, maxDamage = -30 },
	{ name = "combat", interval = 2000, chance = 20, type = COMBAT_FIREDAMAGE, minDamage = -60, maxDamage = -140, range = 6, radius = 3, shootEffect = CONST_ANI_FIRE, effect = CONST_ME_FIREAREA, target = true },
	{ name = "combat", interval = 2000, chance = 20, type = COMBAT_ICEDAMAGE, minDamage = -60, maxDamage = -140, range = 6, radius = 3, shootEffect = CONST_ANI_SMALLICE, effect = CONST_ME_ICEAREA, target = true },
}

monster.defenses = {
	defense = 30,
	armor = 30,
	mitigation = 1.0,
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

-- TibiaWiki: imune a paralisia e ve invisivel.
monster.immunities = {
	{ type = "paralyze", condition = true },
	{ type = "outfit", condition = true },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = false },
}

mType:register(monster)
