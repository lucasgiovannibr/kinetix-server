-- Called by Sugar Daddy, only runs around and does not fight.
-- ASSUMED(15.40): the hit points (reports say that the second tick of a fire field kills it), the outfit and the resistances.
local mType = Game.createMonsterType("Mint Drop")
local monster = {}

monster.description = "a mint drop"
monster.experience = 0
monster.outfit = {
	lookType = 1754,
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
}

monster.elements = {}

monster.immunities = {
	{ type = "paralyze", condition = false },
	{ type = "outfit", condition = false },
	{ type = "invisible", condition = true },
	{ type = "bleed", condition = false },
}

-- Now and then it shows up next to a player
mType.onThink = function(monster, interval)
	if math.random(100) > 15 then
		return
	end
	local players = Game.getSpectators(monster:getPosition(), false, true, 7, 7, 7, 7)
	if #players == 0 then
		return
	end
	local from = monster:getPosition()
	local position = monster:getClosestFreePosition(players[math.random(#players)]:getPosition(), 1, true)
	if position.x ~= 0 and monster:teleportTo(position) then
		from:sendMagicEffect(CONST_ME_POFF)
		monster:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
	end
end

mType:register(monster)
