-- Spirit of Light: wanders around the cities on the day after The Lightbearer was won and heals everybody near it.
-- Nothing can hurt it. It looks like a wisp (wiki).
local mType = Game.createMonsterType("Spirit of Light")
local monster = {}

monster.description = "a spirit of light"
monster.experience = 0
monster.outfit = {
	lookType = 294,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 0,
	lookMount = 0,
}

monster.health = 100
monster.maxHealth = 100
monster.race = "undead"
monster.corpse = 0
monster.speed = 81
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
	attackable = false,
	hostile = false,
	convinceable = false,
	pushable = false,
	rewardBoss = false,
	illusionable = false,
	canPushItems = false,
	canPushCreatures = false,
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
	color = 215,
}

monster.loot = {}

monster.attacks = {}

monster.defenses = {
	defense = 0,
	armor = 0,
}

monster.elements = {}

monster.immunities = {
	{ type = "paralyze", condition = true },
	{ type = "outfit", condition = true },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = true },
}

-- a small mass healing, up to 50 hitpoints
local INTERVAL, RADIUS, HEALING = 2000, 3, 50
local waited = {}

mType.onThink = function(monster, interval)
	local id = monster:getId()
	waited[id] = (waited[id] or 0) + interval
	if waited[id] < INTERVAL then
		return
	end
	waited[id] = 0
	local position = monster:getPosition()
	local hurt = false
	for _, player in ipairs(Game.getSpectators(position, false, true, RADIUS, RADIUS, RADIUS, RADIUS)) do
		if player:getHealth() < player:getMaxHealth() then
			player:addHealth(math.random(HEALING))
			hurt = true
		end
	end
	if hurt then
		position:sendMagicEffect(CONST_ME_MAGIC_BLUE)
	end
end

mType.onDisappear = function(monster, creature)
	if monster:getId() == creature:getId() then
		waited[monster:getId()] = nil
	end
end

mType:register(monster)
