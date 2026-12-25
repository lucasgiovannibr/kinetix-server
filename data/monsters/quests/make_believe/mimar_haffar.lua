-- Mimar Haffar (primeira forma), Make Believe Quest, 15.30 (Summer Update 2026). Boss Difficulty System.
-- Fonte: TibiaWiki/Fandom (lido em 2026-12-05): vida 460.000, experiencia 3.500.000, Archfoe, cooldown 20 h,
-- sem empurrar, empurra itens, ve invisivel, loot (Moonsilver Battle Visor, Moonsilver Spirit Mask, figurine,
-- dirty turban e o loot comum das estatisticas). raceId 2812 e lookType 1953 do staticdata do client 15.40.
-- ASSUMED(15.30): ataques, defesas, velocidade, corpo, resistencias (wiki: "100%?") e chances do loot.
-- Sala em world/custom/make-believe.otbm; fases da luta em scripts/quests/make_believe_quest/mimar_haffar_fight.lua.
-- Tipos de dano (sagrado, fisico e life drain): relato de fansite da estreia; os valores sao ASSUMED(15.30).
local mType = Game.createMonsterType("Mimar Haffar")
local monster = {}

monster.description = "Mimar Haffar"
monster.experience = 3500000
monster.outfit = {
	lookType = 1953,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 0,
	lookMount = 0,
}

monster.health = 460000
monster.maxHealth = 460000
monster.race = "blood"
monster.corpse = 6033 -- ASSUMED(15.30): corpo de djinn
monster.speed = 250 -- ASSUMED(15.30)
monster.manaCost = 0

monster.changeTarget = {
	interval = 4000,
	chance = 10,
}

monster.bosstiary = {
	bossRaceId = 2812,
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
}

-- Chances: loot comum pelas estatisticas do Fandom (10 amostras); pecas, figurine e itens do Boss Difficulty ASSUMED(15.30).
-- Scraps of a Radiant Attire e Cloud in a Bottle so entram a partir do nivel da janela (BossDifficulty.lootItemFactors).
monster.loot = {
	{ name = "crystal coin", chance = 100000, minCount = 11, maxCount = 38 },
	{ name = "platinum coin", chance = 100000, minCount = 32, maxCount = 88 },
	{ name = "emerald bangle", chance = 60000 },
	{ name = "bullseye potion", chance = 60000, minCount = 6, maxCount = 15 },
	{ name = "strong mana potion", chance = 60000, minCount = 15, maxCount = 23 },
	{ name = "great mana potion", chance = 50000, minCount = 25, maxCount = 28 },
	{ name = "amber with a bug", chance = 40000 },
	{ name = "giant emerald", chance = 40000 },
	{ name = "ultimate mana potion", chance = 30000, minCount = 24, maxCount = 32 },
	{ name = "wand of defiance", chance = 30000 },
	{ id = 3039, chance = 30000 }, -- red gem
	{ name = "great spirit potion", chance = 30000, minCount = 26, maxCount = 30 },
	{ name = "blue gem", chance = 30000 },
	{ name = "ultimate health potion", chance = 20000, minCount = 16, maxCount = 19 },
	{ name = "supreme health potion", chance = 20000, minCount = 4, maxCount = 5 },
	{ name = "ultimate spirit potion", chance = 20000, minCount = 11, maxCount = 19 },
	{ name = "yellow gem", chance = 20000, maxCount = 2 },
	{ name = "wooden spellbook", chance = 20000 },
	{ name = "moonstone", chance = 20000 },
	{ name = "amber with a dragonfly", chance = 20000 },
	{ name = "green gem", chance = 20000 },
	{ name = "mastermind potion", chance = 20000, minCount = 6, maxCount = 14 },
	{ name = "berserk potion", chance = 20000, minCount = 8, maxCount = 13 },
	{ name = "gold ring", chance = 20000 },
	{ name = "dragon figurine", chance = 10000 },
	{ name = "spellbook of mind control", chance = 10000 },
	{ name = "dirty turban", chance = 10000 },
	{ id = 54640, chance = 10000, maxCount = 20 }, -- scraps of a radiant attire (nivel 5+)
	{ id = 54651, chance = 500 }, -- cloud in a bottle (nivel 10+)
	{ id = 53229, chance = 1500 }, -- moonsilver battle visor (pity)
	{ id = 53232, chance = 1500 }, -- moonsilver spirit mask (pity)
	{ id = 53231, chance = 1500 }, -- moonsilver nimbus hat (pity) ASSUMED(15.30): a wiki nao diz qual boss o dropa
	{ id = 54268, chance = 400 }, -- figurine of Mimar Haffar
}

-- ASSUMED(15.30): a wiki nao publica os ataques; valores na escala dos da Phosphorus (melee 1500~3600).
monster.attacks = {
	{ name = "melee", interval = 2000, chance = 100, minDamage = -1200, maxDamage = -3200 },
	{ name = "combat", interval = 2000, chance = 20, type = COMBAT_HOLYDAMAGE, minDamage = -1500, maxDamage = -2600, length = 6, spread = 0, effect = CONST_ME_HOLYAREA, target = false },
	{ name = "combat", interval = 2000, chance = 15, type = COMBAT_PHYSICALDAMAGE, minDamage = -1800, maxDamage = -2600, radius = 3, effect = CONST_ME_GROUNDSHAKER, target = false },
	{ name = "combat", interval = 2000, chance = 15, type = COMBAT_HOLYDAMAGE, minDamage = -1400, maxDamage = -2200, range = 7, radius = 2, shootEffect = CONST_ANI_HOLY, effect = CONST_ME_HOLYDAMAGE, target = true },
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_LIFEDRAIN, minDamage = -900, maxDamage = -1600, range = 7, effect = CONST_ME_MAGIC_RED, target = true },
}

monster.defenses = {
	defense = 120,
	armor = 120,
	mitigation = 2.53, -- ASSUMED(15.30): a da Maior Domus (mesmo nivel de boss)
	{ name = "combat", interval = 3000, chance = 10, type = COMBAT_HEALING, minDamage = 1500, maxDamage = 3000, effect = CONST_ME_MAGIC_BLUE, target = false },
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
