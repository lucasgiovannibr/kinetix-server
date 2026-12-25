-- Phosphorus, Make Believe Quest, 15.30 (Summer Update 2026). Boss Difficulty System.
-- No oficial a luta tem 3 estagios: a forma inicial (estagio 1) e a final, Phosphorus (Final), no estagio 3, que e a
-- que da o loot. E o mesmo monstro na luta toda (o nome tambem e o mesmo), com as
-- fases em scripts/quests/make_believe_quest/phosphorus_fight.lua: ataques da forma inicial, experiencia e loot da final.
-- Fonte: TibiaWiki/Fandom (lido em 2026-12-05): ataques da forma inicial (melee 1500~3600+, Holy Strike 1500+,
-- Ice Spear 2100+, Fire Wave 2300~2700+, Mana Drain Beam 400+, Ice Beam 3000+, Paralyze Ring), dano recebido
-- (terra 105%, fogo 95%, energia 100%, gelo 95%), fala, experiencia da final (16.000.000), Nemesis, cooldown 68 h, loot
-- da final (Moonsilver Claymore, Epee, Sceptre, Channeler, Bow, figurine, auric moon sigil). raceId 2826 e lookType 1963
-- do staticdata do client 15.40.
-- ASSUMED(15.30): vida (wiki "?"), teto dos danos ("+" = minimo visto), velocidade, defesas, corpo, loot comum,
-- chances e as outras armas Moonsilver (a wiki nao diz quem as dropa).
local mType = Game.createMonsterType("Phosphorus")
local monster = {}

monster.description = "Phosphorus"
monster.experience = 16000000
monster.outfit = {
	lookType = 1963,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 1,
	lookMount = 0,
}

monster.health = 1000000 -- ASSUMED(15.30)
monster.maxHealth = 1000000
monster.race = "undead"
monster.corpse = 31394 -- ASSUMED(15.30): corpo de lamassu
monster.speed = 250 -- ASSUMED(15.30)
monster.manaCost = 0

monster.changeTarget = {
	interval = 4000,
	chance = 10,
}

monster.bosstiary = {
	bossRaceId = 2826,
	bossRace = RARITY_NEMESIS,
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
	level = 4,
	color = 213,
}

monster.voices = {
	interval = 5000,
	chance = 10,
	{ text = "MY POWER IS ENDLESS!", yell = true },
}

-- Cloud in a Bottle (nivel 10+) e Scraps of a Radiant Attire (nivel 5+) pelo texto da janela; auric moon sigil so no
-- nivel 25+ com a chance do texto da janela (1,25% + 0,05% por nivel; BossDifficulty.lootItemFactors).
monster.loot = {
	{ name = "crystal coin", chance = 100000, minCount = 30, maxCount = 60 },
	{ name = "ultimate mana potion", chance = 40000, minCount = 30, maxCount = 50 },
	{ name = "supreme health potion", chance = 30000, minCount = 10, maxCount = 20 },
	{ name = "ultimate spirit potion", chance = 30000, minCount = 15, maxCount = 25 },
	{ name = "giant emerald", chance = 20000 },
	{ name = "giant sapphire", chance = 20000 },
	{ name = "giant topaz", chance = 20000 },
	{ name = "bullseye potion", chance = 30000, minCount = 10, maxCount = 20 },
	{ name = "mastermind potion", chance = 30000, minCount = 10, maxCount = 20 },
	{ name = "berserk potion", chance = 30000, minCount = 10, maxCount = 20 },
	{ id = 54640, chance = 10000, maxCount = 20 }, -- scraps of a radiant attire (nivel 5+)
	{ id = 54651, chance = 500 }, -- cloud in a bottle (nivel 10+)
	{ id = 54480, chance = 1250 }, -- auric moon sigil (nivel 25+)
	{ id = 53209, chance = 1000 }, -- moonsilver claymore (pity)
	{ id = 53207, chance = 1000 }, -- moonsilver epee (pity)
	{ id = 53221, chance = 1000 }, -- moonsilver sceptre (pity)
	{ id = 53219, chance = 1000 }, -- moonsilver channeler (pity)
	{ id = 53225, chance = 1000 }, -- moonsilver bow (pity)
	-- ASSUMED(15.30): armas Moonsilver sem fonte de drop na wiki
	{ id = 53211, chance = 1000 }, -- moonsilver axe
	{ id = 53213, chance = 1000 }, -- moonsilver chopper
	{ id = 53215, chance = 1000 }, -- moonsilver crusher
	{ id = 53217, chance = 1000 }, -- moonsilver mace
	{ id = 53223, chance = 1000 }, -- moonsilver katar
	{ id = 53227, chance = 1000 }, -- moonsilver crossbow
	{ id = 54270, chance = 400 }, -- figurine of Phosphorus
}

monster.attacks = {
	{ name = "melee", interval = 2000, chance = 100, minDamage = -1500, maxDamage = -3600 },
	-- Holy Strike (3 sqm, alvo)
	{ name = "combat", interval = 2000, chance = 15, type = COMBAT_HOLYDAMAGE, minDamage = -1500, maxDamage = -2200, range = 3, effect = CONST_ME_HOLYDAMAGE, target = true },
	-- Ice Spear (3 sqm, alvo, missil de lanca)
	{ name = "combat", interval = 2000, chance = 15, type = COMBAT_ICEDAMAGE, minDamage = -2100, maxDamage = -2800, range = 3, shootEffect = CONST_ANI_ENCHANTEDSPEAR, effect = CONST_ME_ICEATTACK, target = true },
	-- Fire Wave
	{ name = "combat", interval = 2000, chance = 15, type = COMBAT_FIREDAMAGE, minDamage = -2300, maxDamage = -2700, length = 5, spread = 2, effect = CONST_ME_FIREAREA, target = false },
	-- Mana Drain Beam (5 sqm)
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_MANADRAIN, minDamage = -400, maxDamage = -700, length = 5, spread = 0, effect = CONST_ME_PURPLEENERGY, target = false },
	-- Ice Beam (5 sqm)
	{ name = "combat", interval = 2000, chance = 10, type = COMBAT_ICEDAMAGE, minDamage = -3000, maxDamage = -3600, length = 5, spread = 0, effect = CONST_ME_WATERSPLASH, target = false },
	-- Paralyze Ring (raio 3)
	{ name = "speed", interval = 2000, chance = 10, speedChange = -600, radius = 3, effect = CONST_ME_ICEAREA, target = false, duration = 6000 },
}

monster.defenses = {
	defense = 140,
	armor = 140,
	mitigation = 3.0, -- ASSUMED(15.30)
	{ name = "combat", interval = 3000, chance = 10, type = COMBAT_HEALING, minDamage = 2000, maxDamage = 4000, effect = CONST_ME_HOLYAREA, target = false },
}

-- percent = 100 - dano recebido da wiki
monster.elements = {
	{ type = COMBAT_PHYSICALDAMAGE, percent = 0 },
	{ type = COMBAT_ENERGYDAMAGE, percent = 0 },
	{ type = COMBAT_EARTHDAMAGE, percent = -5 },
	{ type = COMBAT_FIREDAMAGE, percent = 5 },
	{ type = COMBAT_LIFEDRAIN, percent = 0 },
	{ type = COMBAT_MANADRAIN, percent = 0 },
	{ type = COMBAT_DROWNDAMAGE, percent = 0 },
	{ type = COMBAT_ICEDAMAGE, percent = 5 },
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
