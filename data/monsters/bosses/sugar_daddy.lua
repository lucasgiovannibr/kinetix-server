local mType = Game.createMonsterType("Sugar Daddy")
local monster = {}

monster.description = "Sugar Daddy"
monster.experience = 15550
monster.outfit = {
	lookType = 1764,
	lookHead = 0,
	lookBody = 0,
	lookLegs = 0,
	lookFeet = 0,
	lookAddons = 2,
	lookMount = 0,
}

monster.bosstiary = {
	bossRaceId = 2562,
	bossRace = RARITY_BANE,
}

monster.health = 9500
monster.maxHealth = 9500
monster.race = "blood"
monster.corpse = 48416
monster.speed = 250
monster.manaCost = 0

monster.changeTarget = {
	interval = 2000,
	chance = 20,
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
	staticAttackChance = 98,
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
	{ text = "SUGAR!!!", yell = false },
	{ text = "Sweet vengeance!", yell = false },
	{ text = "Let me have a bite!", yell = false },
	{ text = "YOU HAVE BAD BREATH, TAKE A MINT!!!", yell = false },
	{ text = "I LOOOOOOVE CHOCOLATE TRUFFLES!!!", yell = false },
	{ text = "Yummy!", yell = false },
}

monster.loot = {
	{ name = "gold coin", chance = 100000, maxCount = 95 },
	{ name = "platinum coin", chance = 100000, maxCount = 11 },
	{ name = "small enchanted sapphire", chance = 8900 },
	{ id = 3039, chance = 94465, maxCount = 1 }, -- red gem
	{ name = "white gem", chance = 5600, maxCount = 1 },
	{ id = 48114, chance = 1000 }, -- peppermint backpack
	{ id = 45643, chance = 555 }, -- biscuit barrier
	{ id = 45644, chance = 1009 }, -- candy-coated quiver
	{ id = 45639, chance = 555 }, -- cocoa grimoire
	{ id = 45640, chance = 555 }, -- creamy grimoire
	{ id = 45641, chance = 2300 }, -- candy necklace
	{ id = 45642, chance = 7650 }, -- ring of temptation
	{ id = 48254, chance = 11655, maxCount = 1 }, -- churro heart
	{ id = 48250, chance = 46555, maxCount = 1 }, -- dark chocolate coin
	{ id = 48252, chance = 15300, maxCount = 1 }, -- beijinho
	{ id = 45642, chance = 14650, maxCount = 1 }, -- brigadeiro
	{ id = 48249, chance = 54465, maxCount = 1 }, -- milk chocolate coin
	{ id = 48256, chance = 2367, maxCount = 1 }, -- pastry dragon
}

monster.attacks = {
	{ name = "melee", interval = 2000, chance = 20, minDamage = 0, maxDamage = -550 },
	{ name = "combat", interval = 2000, chance = 20, type = COMBAT_DEATHDAMAGE, minDamage = -300, maxDamage = -500, range = 6, effect = CONST_ME_MORTAREA, target = true },
	{ name = "combat", interval = 2000, chance = 18, type = COMBAT_ENERGYDAMAGE, minDamage = -200, maxDamage = -300, radius = 12, effect = CONST_ME_PIXIE_EXPLOSION, target = false },
	{ name = "combat", interval = 2000, chance = 18, type = COMBAT_EARTHDAMAGE, minDamage = -250, maxDamage = -410, radius = 12, effect = CONST_ME_HEARTS, target = false },
}

monster.defenses = {
	defense = 65,
	armor = 55,
	--	mitigation = ???,
	{ name = "combat", interval = 3000, chance = 25, type = COMBAT_HEALING, minDamage = 400, maxDamage = 1500, effect = CONST_ME_MAGIC_BLUE, target = false },
	{ name = "speed", interval = 2000, chance = 15, speedChange = 320, effect = CONST_ME_MAGIC_RED, target = false, duration = 5000 },
}

monster.elements = {
	{ type = COMBAT_PHYSICALDAMAGE, percent = 0 },
	{ type = COMBAT_ENERGYDAMAGE, percent = 25 },
	{ type = COMBAT_EARTHDAMAGE, percent = 20 },
	{ type = COMBAT_FIREDAMAGE, percent = -5 },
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

-- At about 3/4, 1/2 and 1/4 of the health he calls five creatures. The players are powerless until all of them die; if one
-- is still alive after 15 seconds, everybody gets the Intense Hex for one minute and he recovers.
-- ASSUMED(15.40): the mix of the five creatures, the size of the arena and how much he heals.
local PHASES = { 75, 50, 25 }
local MINIONS = { "Cheeky Sugar Cube", "Mint Drop", "Truffle Worker" }
local MINION_COUNT = 5
local MINION_TIME = 15 * 1000
local ARENA_RANGE = 10
local FAIL_HEAL_PERCENT = 10

local powerless = Condition(CONDITION_POWERLESS)
powerless:setParameter(CONDITION_PARAM_TICKS, MINION_TIME)

local intenseHex = Condition(CONDITION_INTENSEHEX)
intenseHex:setParameter(CONDITION_PARAM_BUFF_HEALINGRECEIVED, 50)
intenseHex:setParameter(CONDITION_PARAM_BUFF_DAMAGEDEALT, 50)
intenseHex:setParameter(CONDITION_PARAM_TICKS, 60 * 1000)

local fights = {}

local function startPhase(boss, fight)
	fight.phase = fight.phase + 1
	fight.elapsed = 0
	fight.minions = {}
	fight.players = {}
	for _ = 1, MINION_COUNT do
		local position = boss:getPosition()
		position.x = position.x + math.random(-3, 3)
		position.y = position.y + math.random(-3, 3)
		position = boss:getClosestFreePosition(position, 2, true)
		if position.x == 0 then
			position = boss:getPosition()
		end
		local minion = Game.createMonster(MINIONS[math.random(#MINIONS)], position, true, true)
		if minion then
			fight.minions[#fight.minions + 1] = minion:getId()
		end
	end
	for _, player in ipairs(Game.getSpectators(boss:getPosition(), false, true, ARENA_RANGE, ARENA_RANGE, ARENA_RANGE, ARENA_RANGE)) do
		if player:addCondition(powerless) then
			fight.players[#fight.players + 1] = player:getId()
		end
	end
end

local function endPhase(fight)
	for _, id in ipairs(fight.minions) do
		local minion = Creature(id)
		if minion then
			minion:remove()
		end
	end
	for _, id in ipairs(fight.players) do
		local player = Player(id)
		if player then
			player:removeCondition(CONDITION_POWERLESS)
		end
	end
	fight.minions = nil
end

mType.onThink = function(boss, interval)
	local id = boss:getId()
	local fight = fights[id]
	if not fight then
		fight = { phase = 0 }
		fights[id] = fight
	end

	if not fight.minions then
		local threshold = PHASES[fight.phase + 1]
		if threshold and boss:getHealth() * 100 <= boss:getMaxHealth() * threshold then
			startPhase(boss, fight)
		end
		return
	end

	local alive = false
	for _, minionId in ipairs(fight.minions) do
		if Creature(minionId) then
			alive = true
			break
		end
	end
	fight.elapsed = fight.elapsed + interval
	if not alive then
		endPhase(fight)
	elseif fight.elapsed >= MINION_TIME then
		local players = fight.players
		endPhase(fight)
		for _, playerId in ipairs(players) do
			local player = Player(playerId)
			if player and player:getPosition():getDistance(boss:getPosition()) <= ARENA_RANGE then
				player:addCondition(intenseHex)
				player:getPosition():sendMagicEffect(CONST_ME_STUN)
			end
		end
		boss:addHealth(math.floor(boss:getMaxHealth() * FAIL_HEAL_PERCENT / 100))
		boss:getPosition():sendMagicEffect(CONST_ME_MAGIC_BLUE)
	end
end

mType.onDisappear = function(boss, creature)
	if boss:getId() ~= creature:getId() then
		return
	end
	local fight = fights[boss:getId()]
	if fight then
		if fight.minions then
			endPhase(fight)
		end
		fights[boss:getId()] = nil
	end
end

mType:register(monster)
