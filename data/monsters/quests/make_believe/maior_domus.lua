-- Maior Domus (primeira forma), Make Believe Quest, 15.30 (Summer Update 2026). Boss Difficulty System.
-- Fonte: TibiaWiki/Fandom (lido em 2026-12-05): experiencia 3.500.000, mitigation 2.53, Archfoe, cooldown 20 h,
-- dano recebido (fisico 70%, terra 85%, fogo 75%, morte 75%, energia 90%, sagrado 75%, gelo 80%), falas, loot
-- (Moonsilver Strike Helm, Moonsilver Trail Hood, figurine). raceId 2815 e lookType 1959 do staticdata do client 15.40.
-- ASSUMED(15.30): vida (wiki em branco; usada a da Mimar Haffar, mesma experiencia), ataques, velocidade, corpo,
-- loot comum e chances. Sala em world/custom/make-believe.otbm; fases em
-- scripts/quests/make_believe_quest/maior_domus_fight.lua.
local mType = Game.createMonsterType("Maior Domus")
local monster = {}

monster.description = "Maior Domus"
monster.experience = 3500000
monster.outfit = {
	lookType = 1959,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 2,
	lookMount = 0,
}

monster.health = 460000 -- ASSUMED(15.30)
monster.maxHealth = 460000
monster.race = "blood"
monster.corpse = 18126 -- ASSUMED(15.30): corpo de gladiador
monster.speed = 250 -- ASSUMED(15.30)
monster.manaCost = 0

monster.changeTarget = {
	interval = 4000,
	chance = 10,
}

monster.bosstiary = {
	bossRaceId = 2815,
	bossRace = RARITY_ARCHFOE,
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

-- Loot comum ASSUMED(15.30) (mesmo perfil da Mimar Haffar); pecas e figurine da wiki, chances ASSUMED.
-- Scraps of a Radiant Attire (nivel 7+) e Cloud in a Bottle (nivel 10+) pelo texto da janela.
monster.loot = {
	{ name = "crystal coin", chance = 100000, minCount = 11, maxCount = 38 },
	{ name = "platinum coin", chance = 100000, minCount = 32, maxCount = 88 },
	{ name = "ultimate mana potion", chance = 30000, minCount = 24, maxCount = 32 },
	{ name = "ultimate health potion", chance = 30000, minCount = 16, maxCount = 19 },
	{ name = "supreme health potion", chance = 20000, minCount = 4, maxCount = 5 },
	{ name = "ultimate spirit potion", chance = 20000, minCount = 11, maxCount = 19 },
	{ name = "giant emerald", chance = 20000 },
	{ name = "blue gem", chance = 30000 },
	{ id = 3039, chance = 30000 }, -- red gem
	{ name = "green gem", chance = 20000 },
	{ name = "yellow gem", chance = 20000, maxCount = 2 },
	{ name = "bullseye potion", chance = 30000, minCount = 6, maxCount = 15 },
	{ name = "mastermind potion", chance = 20000, minCount = 6, maxCount = 14 },
	{ name = "berserk potion", chance = 20000, minCount = 8, maxCount = 13 },
	{ name = "dragon figurine", chance = 10000 },
	{ id = 54640, chance = 10000, maxCount = 20 }, -- scraps of a radiant attire (nivel 7+)
	{ id = 54651, chance = 500 }, -- cloud in a bottle (nivel 10+)
	{ id = 53233, chance = 1500 }, -- moonsilver strike helm (pity)
	{ id = 53230, chance = 1500 }, -- moonsilver trail hood (pity)
	{ id = 54269, chance = 400 }, -- figurine of Maior Domus
}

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
