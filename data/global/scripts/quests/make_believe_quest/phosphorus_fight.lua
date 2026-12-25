-- Fight of Phosphorus (Make Believe Quest), in three rooms. He is one creature from the start to the end, so that the difficulty, the
-- time and the reward of the lever stay with him; while the second room is played he waits in the third one.
-- From the wikis:
-- Room 1: he cannot be hurt. He goes to the pedestals of a vocation, and a Rival of that vocation appears in the north: it has to die
-- on its own pedestals. Elsewhere, the boss gets a charge: he hits harder and takes less damage. The order is always knight, paladin,
-- sorcerer, druid, monk. After five he goes north and can be hurt for 40 seconds; then it starts again, until he flees. The first
-- player to use the teleporter in the east takes everybody along.
-- Room 2: Maior Domus in the arena and Mimar Haffar out of it, four Moonsilver Sentinels that always come back and two Storms that
-- cannot be hurt and root who is near; one more for each boss at half health. If Maior Domus leaves the middle, the middle explodes,
-- again and again, and he gets charges. When he dies, Mimar Haffar comes in with five charges and throws an agony spell that also
-- makes the storms it hits explode. Another teleporter appears when both are dead.
-- Room 3: Phosphorus ignores challenges and may cause fear. Disruptive Energies explode after 4 seconds, Sanctified Draining Rifts
-- take 40% of the current health, and a curse takes 10% of the maximum health each second for 8 seconds, plus a last hit of 25% to
-- 30%, unless the character reaches the Shimmering Field.
-- Difficulty 10: protectors also come while he can be hurt, an augur waits where each rival has to go, sentinels leave fields that make
-- the storms stronger, and there are draining fields in the last room. 25: his area spells take the whole last room, with more fields.
-- ASSUMED(15.30): every number in "config" with this mark, because no source gives it.
PhosphorusFight = PhosphorusFight or {}
local Fight = PhosphorusFight

local ROOM1, ROOM2, ROOM3 = Position(34400, 32440, 4), Position(34440, 32440, 4), Position(34480, 32440, 4)
local at, between, distance, count = MakeBelieve.at, MakeBelieve.between, MakeBelieve.distance, MakeBelieve.count
local spawn, shout, reaches, areaEffect = MakeBelieve.spawn, MakeBelieve.shout, MakeBelieve.reaches, MakeBelieve.areaEffect

local config = {
	tick = 500,
	teleporter = 54608,
	first = {
		north = at(ROOM1, 0, -9),
		wall = at(ROOM1, 0, -12),
		teleporter = at(ROOM1, 12, 0),
		-- "at" is the first of the four pedestals
		rivals = {
			{ name = "Knight Rival", vocation = VOCATION.BASE_ID.KNIGHT, at = at(ROOM1, 11, 5) },
			{ name = "Paladin Rival", vocation = VOCATION.BASE_ID.PALADIN, at = at(ROOM1, 0, 10) },
			{ name = "Sorcerer Rival", vocation = VOCATION.BASE_ID.SORCERER, at = at(ROOM1, 11, -6) },
			{ name = "Druid Rival", vocation = VOCATION.BASE_ID.DRUID, at = at(ROOM1, -12, -6) },
			{ name = "Monk Rival", vocation = VOCATION.BASE_ID.MONK, at = at(ROOM1, -12, 5) },
		},
		start = 8, -- seconds to the first rival, ASSUMED(15.30)
		pause = 4, -- seconds between a rival and the next one, ASSUMED(15.30)
		otherVocation = 1.3, -- damage of a rival to the other vocations, ASSUMED(15.30)
		vulnerable = 40, -- seconds
		warnings = { { left = 20, text = "THE TEST IS NEARLY OVER" }, { left = 5, text = "THE TEST ENDS NOW!" } },
		chargeDamage = 0.1, -- for each charge, ASSUMED(15.30)
		chargeProtection = 0.1, -- for each charge, ASSUMED(15.30)
		maxProtection = 0.5, -- ASSUMED(15.30)
		protectors = { amount = 4, respawn = 20 }, -- ASSUMED(15.30)
	},
	second = {
		arrival = at(ROOM2, 0, 8),
		outside = at(ROOM2, 0, -10),
		teleporter = at(ROOM2, 11, 0),
		sentinels = { amount = 4, respawn = 8 }, -- seconds, ASSUMED(15.30)
		storms = 2,
		storm = {
			root = 5, -- seconds
			every = 6, -- seconds, ASSUMED(15.30)
			radius = 2, -- ASSUMED(15.30)
			boostedRadius = 3, -- difficulty 10, ASSUMED(15.30)
			boostedFor = 15, -- seconds, ASSUMED(15.30)
			field = 20, -- seconds, ASSUMED(15.30)
			damage = { 2000, 2600 }, -- hit by the spell of Mimar Haffar; the least comes from the wiki
		},
		middle = {
			leash = 3, -- how far Maior Domus may be, ASSUMED(15.30)
			fuse = 3, -- seconds
			radius = 3, -- ASSUMED(15.30)
			damage = { 3000, 3800 }, -- the least comes from the wiki
		},
		domusCharge = 0.02, -- more damage for each charge of Maior Domus, also for the sentinels, ASSUMED(15.30)
		maxCharges = 50, -- ASSUMED(15.30)
		stormCharge = 0.05, -- more damage for each storm that came with a boss, ASSUMED(15.30)
		mimarCharges = 5,
		mimarCharge = 0.05, -- more damage for each charge, ASSUMED(15.30)
		bolt = { every = { 7, 11 }, radius = 2, damage = { 1500, 2000 } }, -- ASSUMED(15.30), but the least damage
	},
	third = {
		arrival = at(ROOM3, 0, 9),
		energies = { every = 5, life = 4, radius = 1, damage = { 1500, 2200 } }, -- ASSUMED(15.30), but the life
		rifts = { item = 54325, every = 6, max = 6, damage = 0.4 }, -- ASSUMED(15.30), but the damage
		curse = { every = { 18, 25 }, field = 54478, seconds = 8, damage = 0.1, last = { 25, 30 } }, -- "every": ASSUMED(15.30)
		fear = { every = { 12, 20 }, range = 6 }, -- 3 seconds of fear; ASSUMED(15.30)
		drain = { item = 54395, amount = 4, amountLevel25 = 8, moves = 12, damage = 0.05 }, -- difficulty 10, ASSUMED(15.30)
		wholeRoom = { every = { 12, 18 }, damage = { 1200, 2000 } }, -- difficulty 25, ASSUMED(15.30)
	},
}
Fight.config = config

local ICON_CHARGES, ICON_STORM, ICON_CURSE = "phosphorus-charges", "storm-charges", "phosphorus-curse"

local rooted = Condition(CONDITION_ROOTED)
rooted:setParameter(CONDITION_PARAM_TICKS, config.second.storm.root * 1000)

local feared = Condition(CONDITION_FEARED)
feared:setParameter(CONDITION_PARAM_TICKS, 3000)

local function hurt(attacker, player, combatType, range, effect)
	local damage = -math.random(range[1], range[2])
	doTargetCombatHealth(attacker, player, combatType, damage, damage, effect)
end

local function setCharges(monster, key, icon, charges)
	if charges > 0 then
		monster:setIcon(key, CreatureIconCategory_Quests, icon, charges)
	else
		monster:removeIcon(key)
	end
end

-- He keeps his target when somebody challenges him.
local function ignoreChallenge(state, monster)
	local id = monster:getId()
	local target = monster:getTarget()
	local before = state.targets[id] and Creature(state.targets[id])
	if monster:isChallenged() and before and target and before:getId() ~= target:getId() and before:getHealth() > 0 and monster:isTarget(before) and distance(before:getPosition(), monster:getPosition()) <= 8 then
		monster:selectTarget(before)
		return
	end
	state.targets[id] = target and target:getId() or nil
end

----------------------------------------------------------------------------------------------------
-- Items on the floor
----------------------------------------------------------------------------------------------------

local function place(state, id, position)
	Game.createItem(id, 1, position)
	table.insert(state.items, { id = id, position = position })
end

local function take(state, index)
	local info = table.remove(state.items, index)
	local tile = Tile(info.position)
	local item = tile and tile:getItemById(info.id)
	if item then
		item:remove()
	end
end

---@return number|nil index of the item of the fight in this place
local function itemAt(state, id, position)
	for index, info in ipairs(state.items) do
		if info.id == id and info.position == position then
			return index
		end
	end
	return nil
end

local function countItems(state, id)
	local total = 0
	for _, info in ipairs(state.items) do
		total = total + (info.id == id and 1 or 0)
	end
	return total
end

local function takeAll(state, id)
	for index = #state.items, 1, -1 do
		if not id or state.items[index].id == id then
			take(state, index)
		end
	end
end

local function roomPosition(state, center, halfWidth, halfHeight)
	return MakeBelieve.randomPosition(center, halfWidth, halfHeight, function(position)
		for _, info in ipairs(state.items) do
			if info.position == position then
				return false
			end
		end
		return true
	end)
end

local function placeTeleporter(state, position)
	place(state, config.teleporter, position)
	position:sendMagicEffect(CONST_ME_TELEPORT)
	shout(state, "A TELEPORTER HAS APPEARED!", position)
end

local function removeMinions(state)
	for id in pairs(state.minions) do
		MakeBelieve.removeMonster(id)
	end
	state.minions = {}
end

-- Keeps a number of creatures of a kind alive.
local function keep(state, group, name, amount, respawn, time, center, halfWidth, halfHeight, paused)
	for id in pairs(group.alive) do
		if not Monster(id) then
			group.alive[id] = nil
			table.insert(group.returns, time + respawn * 1000)
		end
	end
	while count(group.alive) + #group.returns < amount do
		table.insert(group.returns, time)
	end
	if paused then
		return
	end
	for i = #group.returns, 1, -1 do
		if time >= group.returns[i] then
			local position = MakeBelieve.randomPosition(center, halfWidth, halfHeight)
			local monster = position and spawn(state, name, position)
			if monster then
				table.remove(group.returns, i)
				group.alive[monster:getId()] = true
				if name == "Moonsilver Sentinel" then
					monster:registerEvent("PhosphorusSentinelDeath")
				end
			end
		end
	end
end

----------------------------------------------------------------------------------------------------
-- Room 1
----------------------------------------------------------------------------------------------------

local function onPedestals(rival, position)
	local dx, dy = position.x - rival.at.x, position.y - rival.at.y
	-- the whole area of 3x4 tiles counts
	return position.z == rival.at.z and dx >= -1 and dx <= 2 and dy >= -1 and dy <= 1
end

local function callRival(state, boss)
	local rival = config.first.rivals[state.converted + 1]
	boss:teleportTo(rival.at)
	rival.at:sendMagicEffect(CONST_ME_TELEPORT)
	local monster = spawn(state, rival.name, config.first.north)
	if not monster then
		return -- the next tick tries again
	end
	state.rival = monster:getId()
	monster:registerEvent("PhosphorusRivalDeath")
	if state.level >= 10 then
		local position = MakeBelieve.randomPosition(rival.at, 2, 2)
		if position then
			spawn(state, "Moonsilver Augur", position)
		end
	end
end

local function startTest(state, boss, time)
	state.vulnerableUntil = time + config.first.vulnerable * 1000
	state.warned = 0
	boss:teleportTo(config.first.north)
	config.first.north:sendMagicEffect(CONST_ME_TELEPORT)
	boss:immune(false)
	shout(state, "THE TEST BEGINS NOW!", config.first.north)
end

local function thinkFirst(state, boss, time)
	local first = config.first
	keep(state, state.protectors, "Moonsilver Protector", first.protectors.amount, first.protectors.respawn, time, ROOM1, 9, 7, state.vulnerableUntil and state.level < 10)
	if state.vulnerableUntil then
		local warning = first.warnings[state.warned + 1]
		if time >= state.vulnerableUntil then
			state.vulnerableUntil = nil
			state.converted = 0
			state.nextRival = time + first.pause * 1000
			boss:immune(true)
			shout(state, "IT STARTS AGAIN!", boss:getPosition())
		elseif warning and time >= state.vulnerableUntil - warning.left * 1000 then
			state.warned = state.warned + 1
			shout(state, warning.text, boss:getPosition())
		end
		return
	end
	if state.rival and not Monster(state.rival) then
		-- it left without dying: the same one comes again
		state.rival = nil
		state.nextRival = time + first.pause * 1000
	end
	if not state.rival and time >= state.nextRival then
		if state.converted >= #first.rivals then
			startTest(state, boss, time)
		else
			callRival(state, boss)
		end
	end
end

local rivalDeath = CreatureEvent("PhosphorusRivalDeath")
function rivalDeath.onDeath(creature)
	local state = Fight.state
	if not state or state.room ~= 1 or creature:getId() ~= state.rival then
		return true
	end
	local position = creature:getPosition()
	state.rival = nil
	state.nextRival = systemTime() + config.first.pause * 1000
	if onPedestals(config.first.rivals[state.converted + 1], position) then
		state.converted = state.converted + 1
		position:sendMagicEffect(CONST_ME_HOLYAREA)
		shout(state, "YOU CONVERTED THE ENERGY!", position)
		-- ASSUMED(15.30): how the counter of the north wall looks
		shout(state, string.format("%d / %d", state.converted, #config.first.rivals), config.first.wall)
	else
		-- ASSUMED(15.30): the same rival comes again after a mistake
		state.charges = state.charges + 1
		shout(state, "YOU FAILED TO CONVERT THE POWER!", position)
		local boss = Monster(state.bossId)
		if boss then
			setCharges(boss, ICON_CHARGES, CreatureIconQuests_ArrowUp, state.charges)
		end
	end
	return true
end
rivalDeath:register()

local function flee(state, boss)
	state.room = 0 -- between two rooms
	state.vulnerableUntil = nil
	state.charges = 0
	setCharges(boss, ICON_CHARGES, CreatureIconQuests_ArrowUp, 0)
	boss:immune(true)
	shout(state, "PHOSPHORUS ESCAPED - CHASE AFTER HIM!", boss:getPosition())
	boss:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
	removeMinions(state)
	boss:setMoveLocked(false)
	boss:teleportTo(ROOM3)
	boss:setMoveLocked(true)
	boss:setHealth(boss:getMaxHealth())
	state.next = 2
	placeTeleporter(state, config.first.teleporter)
end

-- Charges of the first room, and the last blow of that room makes him flee.
local bossHealth = CreatureEvent("PhosphorusHealth")
function bossHealth.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	local state = Fight.state
	if not state or creature:getId() ~= state.bossId or state.room ~= 1 or primaryType == COMBAT_HEALING then
		return primaryDamage, primaryType, secondaryDamage, secondaryType
	end
	local factor = 1 - math.min(config.first.maxProtection, state.charges * config.first.chargeProtection)
	local first, second = math.floor(math.abs(primaryDamage) * factor), math.floor(math.abs(secondaryDamage) * factor)
	local health = creature:getHealth()
	if first + second >= health then
		first, second = health - 1, 0
		if not state.fleeing then
			state.fleeing = true
			addEvent(function()
				local boss = Monster(state.bossId)
				if Fight.state == state and boss then
					flee(state, boss)
				end
			end, 50)
		end
	end
	return -first, primaryType, -second, secondaryType
end
bossHealth:register()

----------------------------------------------------------------------------------------------------
-- Room 2
----------------------------------------------------------------------------------------------------

local function addStorm(state, time)
	local position = MakeBelieve.randomPosition(ROOM2, 9, 7)
	local storm = position and spawn(state, "Storm", position)
	if storm then
		storm:setMoveLocked(true)
		storm:immune(true)
		state.storms[storm:getId()] = { nextRoot = time + config.second.storm.every * 1000, boostedUntil = 0 }
	end
end

local function thinkStorms(state, time)
	local storm = config.second.storm
	for id, info in pairs(state.storms) do
		local monster = Monster(id)
		if monster then
			if math.random(2) == 1 then
				MakeBelieve.wander(monster)
			end
			local center = monster:getPosition()
			local field = state.level >= 10 and itemAt(state, config.third.drain.item, center)
			if field then
				take(state, field)
				info.boostedUntil = time + storm.boostedFor * 1000
				center:sendMagicEffect(CONST_ME_PURPLEENERGY)
			end
			if time >= info.nextRoot then
				info.nextRoot = time + storm.every * 1000
				local radius = time < info.boostedUntil and storm.boostedRadius or storm.radius
				areaEffect(center, radius, CONST_ME_ROOTS)
				for _, player in ipairs(MakeBelieve.players(state)) do
					if reaches(center, radius, player:getPosition()) then
						player:addCondition(rooted)
					end
				end
			end
		end
	end
	for index = #state.items, 1, -1 do
		local info = state.items[index]
		if info.ends and time >= info.ends then
			take(state, index)
		end
	end
end

local function chargeDomus(state, domus)
	state.domusCharges = math.min(config.second.maxCharges, state.domusCharges + 1)
	setCharges(domus, ICON_CHARGES, CreatureIconQuests_ArrowUp, state.domusCharges)
end

local function thinkMiddle(state, domus, time)
	local middle = config.second.middle
	if state.explosion and time >= state.explosion then
		state.explosion = nil
		areaEffect(ROOM2, middle.radius, CONST_ME_ENERGYAREA)
		shout(state, "The clashing auras trigger a devastating explosion!", ROOM2)
		for _, player in ipairs(MakeBelieve.players(state)) do
			if reaches(ROOM2, middle.radius, player:getPosition()) then
				hurt(Monster(state.mimar) or domus or 0, player, COMBAT_ENERGYDAMAGE, middle.damage, CONST_ME_ENERGYHIT)
			end
		end
	end
	if domus and distance(domus:getPosition(), ROOM2) > middle.leash then
		if time >= state.nextDomusCharge then
			state.nextDomusCharge = time + 1000
			chargeDomus(state, domus)
		end
		-- ASSUMED(15.30): a dead Mimar Haffar does not prepare it any more
		if not state.explosion and Monster(state.mimar) then
			state.explosion = time + middle.fuse * 1000
			areaEffect(ROOM2, middle.radius, CONST_ME_PURPLEENERGY)
			shout(state, "The middle of the room is charging up!", ROOM2)
		end
	end
end

function Fight.throwBolt(state, mimar, center)
	local second = config.second
	mimar:getPosition():sendDistanceEffect(center, CONST_ANI_ENERGYBALL)
	areaEffect(center, second.bolt.radius, CONST_ME_AGONY)
	local players = MakeBelieve.players(state)
	for _, player in ipairs(players) do
		if reaches(center, second.bolt.radius, player:getPosition()) then
			hurt(mimar, player, COMBAT_AGONYDAMAGE, second.bolt.damage, CONST_ME_AGONY)
		end
	end
	for id in pairs(state.storms) do
		local storm = Monster(id)
		if storm and reaches(center, second.bolt.radius, storm:getPosition()) then
			areaEffect(storm:getPosition(), second.storm.radius, CONST_ME_ENERGYAREA)
			for _, player in ipairs(players) do
				if reaches(storm:getPosition(), second.storm.radius, player:getPosition()) then
					hurt(mimar, player, COMBAT_ENERGYDAMAGE, second.storm.damage, CONST_ME_ENERGYHIT)
				end
			end
		end
	end
	local domus = Monster(state.domus)
	if domus and reaches(center, second.bolt.radius, domus:getPosition()) then
		chargeDomus(state, domus)
	end
end

local function thinkSecond(state, time)
	local second = config.second
	local domus, mimar = Monster(state.domus), Monster(state.mimar)
	keep(state, state.sentinels, "Moonsilver Sentinel", second.sentinels.amount, second.sentinels.respawn, time, ROOM2, 9, 7)
	for key, monster in pairs({ domus = domus, mimar = mimar }) do
		if not state.stormOf[key] and monster:getHealth() <= monster:getMaxHealth() / 2 then
			state.stormOf[key] = true
			addStorm(state, time)
			for _, boss in pairs({ domus = domus, mimar = mimar }) do
				boss:setIcon(ICON_STORM, CreatureIconCategory_Quests, CreatureIconQuests_Energy, count(state.stormOf))
			end
		end
	end
	thinkStorms(state, time)
	thinkMiddle(state, domus, time)
	if domus then
		ignoreChallenge(state, domus)
	elseif mimar and not state.mimarInside then
		state.mimarInside = true
		mimar:setMoveLocked(false)
		mimar:teleportTo(ROOM2)
		ROOM2:sendMagicEffect(CONST_ME_TELEPORT)
		setCharges(mimar, ICON_CHARGES, CreatureIconQuests_ArrowUp, second.mimarCharges)
	end
	if mimar and time >= state.nextBolt then
		state.nextBolt = time + between(second.bolt.every)
		local players = MakeBelieve.players(state)
		local target = mimar:getTarget() or players[math.random(math.max(1, #players))]
		if target then
			Fight.throwBolt(state, mimar, target:getPosition())
		end
	end
	if not domus and not mimar then
		state.room = 0
		state.next = 3
		removeMinions(state)
		takeAll(state)
		placeTeleporter(state, second.teleporter)
	end
end

local sentinelDeath = CreatureEvent("PhosphorusSentinelDeath")
function sentinelDeath.onDeath(creature)
	local state = Fight.state
	local position = creature:getPosition()
	if state and state.room == 2 and state.level >= 10 and not itemAt(state, config.third.drain.item, position) then
		-- ASSUMED(15.30): how the field looks
		place(state, config.third.drain.item, position)
		state.items[#state.items].ends = systemTime() + config.second.storm.field * 1000
	end
	return true
end
sentinelDeath:register()

local function startSecond(state, time)
	local second = config.second
	state.room = 2
	state.sentinels = { alive = {}, returns = {} }
	state.storms, state.stormOf = {}, {}
	state.domusCharges, state.nextDomusCharge, state.explosion = 0, 0, nil
	state.nextBolt = time + between(second.bolt.every)
	local domus = spawn(state, "Final|Maior Domus", ROOM2)
	local mimar = spawn(state, "Final|Mimar Haffar", second.outside)
	state.domus, state.mimar = domus and domus:getId() or 0, mimar and mimar:getId() or 0
	if mimar then
		mimar:setMoveLocked(true)
	end
	for _ = 1, second.storms do
		addStorm(state, time)
	end
end

----------------------------------------------------------------------------------------------------
-- Room 3
----------------------------------------------------------------------------------------------------

local function clearCurse(state)
	local curse = state.curse
	if not curse then
		return
	end
	state.curse = nil
	takeAll(state, config.third.curse.field)
	local player = Creature(curse.id)
	if player then
		player:removeIcon(ICON_CURSE)
	end
end

function Fight.curse(state, player, time)
	local position = roomPosition(state, ROOM3, 10, 9)
	if not position then
		return
	end
	-- ASSUMED(15.30): which icon shows the counter
	state.curse = { id = player:getId(), count = 0, nextTick = time }
	place(state, config.third.curse.field, position)
	player:getPosition():sendMagicEffect(CONST_ME_MORTAREA)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have been cursed.")
end

local function thinkCurse(state, players, time)
	local curse, third = state.curse, config.third
	if not curse then
		if time >= state.nextCurse and #players > 0 then
			state.nextCurse = time + between(third.curse.every)
			Fight.curse(state, players[math.random(#players)], time)
		end
		return
	end
	local player
	for _, other in ipairs(players) do
		if other:getId() == curse.id then
			player = other
		end
	end
	if not player then
		clearCurse(state)
	elseif time >= curse.nextTick then
		curse.nextTick = curse.nextTick + 1000
		curse.count = curse.count + 1
		if curse.count > third.curse.seconds then
			clearCurse(state)
			MakeBelieve.agony(player, math.random(third.curse.last[1], third.curse.last[2]) / 100)
		else
			player:setIcon(ICON_CURSE, CreatureIconCategory_Quests, CreatureIconQuests_BrownSkull, curse.count)
			MakeBelieve.agony(player, third.curse.damage)
		end
	end
end

-- What happens to a player on a field of the last room.
---@return boolean the field did something
function Fight.enterField(player, position)
	local state = Fight.state
	if not state or state.room ~= 3 then
		return false
	end
	local rift = itemAt(state, config.third.rifts.item, position)
	if rift then
		take(state, rift)
		local damage = -math.floor(player:getHealth() * config.third.rifts.damage)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "The rift devours your energy.")
		doTargetCombatHealth(0, player, COMBAT_AGONYDAMAGE, damage, damage, CONST_ME_AGONY)
		return true
	end
	if state.curse and state.curse.id == player:getId() and itemAt(state, config.third.curse.field, position) then
		clearCurse(state)
		position:sendMagicEffect(CONST_ME_HOLYAREA)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "The curse fades as you enter the field.")
		return true
	end
	return false
end

for _, id in ipairs({ config.third.rifts.item, config.third.curse.field }) do
	local field = MoveEvent()
	function field.onStepIn(creature, item, position, fromPosition)
		local player = creature:getPlayer()
		if player then
			Fight.enterField(player, position)
		end
		return true
	end
	field:type("stepin")
	field:id(id)
	field:register()
end

local function thinkDrain(state, players, time)
	local drain = config.third.drain
	if time >= state.nextDrainMove then
		state.nextDrainMove = time + drain.moves * 1000
		takeAll(state, drain.item)
		for _ = 1, state.level >= 25 and drain.amountLevel25 or drain.amount do
			local position = roomPosition(state, ROOM3, 11, 10)
			if position then
				place(state, drain.item, position)
			end
		end
	end
	if time >= state.nextDrain then
		state.nextDrain = time + 1000
		for _, player in ipairs(players) do
			if itemAt(state, drain.item, player:getPosition()) then
				MakeBelieve.agony(player, drain.damage)
			end
		end
	end
end

local function thinkThird(state, boss, time)
	local third = config.third
	local players = MakeBelieve.players(state)
	ignoreChallenge(state, boss)

	if time >= state.nextEnergy then
		state.nextEnergy = time + third.energies.every * 1000
		local position = MakeBelieve.randomPosition(ROOM3, 10, 9)
		local energy = position and spawn(state, "Disruptive Energy", position)
		if energy then
			energy:setMoveLocked(true)
			energy:immune(true)
			state.energies[energy:getId()] = time + third.energies.life * 1000
		end
	end
	for id, ends in pairs(state.energies) do
		local energy = Monster(id)
		if not energy then
			state.energies[id] = nil
		elseif time >= ends then
			local center = energy:getPosition()
			state.energies[id] = nil
			state.minions[id] = nil
			energy:remove()
			areaEffect(center, third.energies.radius, CONST_ME_ENERGYAREA)
			for _, player in ipairs(players) do
				if reaches(center, third.energies.radius, player:getPosition()) then
					hurt(boss, player, COMBAT_ENERGYDAMAGE, third.energies.damage, CONST_ME_ENERGYHIT)
				end
			end
		end
	end

	if time >= state.nextRift then
		state.nextRift = time + third.rifts.every * 1000
		local position = countItems(state, third.rifts.item) < third.rifts.max and roomPosition(state, ROOM3, 11, 10)
		if position then
			place(state, third.rifts.item, position)
		end
	end

	thinkCurse(state, players, time)

	if time >= state.nextFear then
		state.nextFear = time + between(third.fear.every)
		local target = boss:getTarget()
		if target and target:isPlayer() and distance(target:getPosition(), boss:getPosition()) <= third.fear.range then
			target:addCondition(feared)
			target:getPosition():sendMagicEffect(CONST_ME_BLUE_GHOST)
		end
	end
	if state.level >= 10 then
		thinkDrain(state, players, time)
	end
	if state.level >= 25 and time >= state.nextWholeRoom then
		state.nextWholeRoom = time + between(third.wholeRoom.every)
		local ice = math.random(2) == 1
		for x = -13, 13 do
			for y = -12, 12 do
				local position = at(ROOM3, x, y)
				local tile = Tile(position)
				if tile and tile:isWalkable(false, false, false, true, true) then
					position:sendMagicEffect(ice and CONST_ME_ICEAREA or CONST_ME_FIREAREA)
				end
			end
		end
		for _, player in ipairs(players) do
			hurt(boss, player, ice and COMBAT_ICEDAMAGE or COMBAT_FIREDAMAGE, third.wholeRoom.damage, CONST_ME_NONE)
		end
	end
end

local function startThird(state, boss, time)
	local third = config.third
	state.room = 3
	state.energies = {}
	state.nextEnergy = time + third.energies.every * 1000
	state.nextRift = time + third.rifts.every * 1000
	state.nextCurse = time + between(third.curse.every)
	state.nextFear = time + between(third.fear.every)
	state.nextWholeRoom = time + between(third.wholeRoom.every)
	state.nextDrainMove, state.nextDrain = time, time
	boss:setMoveLocked(false)
	boss:immune(false)
end

----------------------------------------------------------------------------------------------------
-- From a room to the next one
----------------------------------------------------------------------------------------------------

---@return boolean
function Fight.useTeleporter(position)
	local state = Fight.state
	local boss = state and Monster(state.bossId)
	if not boss or not state.next or not itemAt(state, config.teleporter, position) then
		return false
	end
	local room = state.next
	state.next = nil
	takeAll(state)
	local arrival = room == 2 and config.second.arrival or config.third.arrival
	for _, player in ipairs(Zone(state.zoneName):getPlayers()) do
		player:teleportTo(MakeBelieve.randomPosition(arrival, 2, 1) or arrival)
	end
	arrival:sendMagicEffect(CONST_ME_TELEPORT)
	if room == 2 then
		startSecond(state, systemTime())
	else
		startThird(state, boss, systemTime())
	end
	return true
end

local teleporter = Action()
function teleporter.onUse(player, item, fromPosition)
	return Fight.useTeleporter(item:getPosition())
end
teleporter:id(config.teleporter)
teleporter:register()

-- Damage that the players take: charges of the bosses, and rivals against another vocation.
local playerDamage = CreatureEvent("PhosphorusCharges")
function playerDamage.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	local state = Fight.state
	-- agony is a share of the health
	if not state or not attacker or primaryType == COMBAT_HEALING or primaryType == COMBAT_AGONYDAMAGE then
		return primaryDamage, primaryType, secondaryDamage, secondaryType
	end
	local id, factor = attacker:getId(), 1
	if state.room == 1 then
		if id == state.bossId then
			factor = 1 + state.charges * config.first.chargeDamage
		elseif id == state.rival then
			local player = creature:getPlayer()
			local rival = config.first.rivals[state.converted + 1]
			if player and rival and player:getVocation():getBaseId() ~= rival.vocation then
				factor = config.first.otherVocation
			end
		end
	elseif state.room == 2 then
		local second = config.second
		local storms = 1 + count(state.stormOf) * second.stormCharge
		if id == state.domus then
			factor = storms + state.domusCharges * second.domusCharge
		elseif state.sentinels.alive[id] then
			factor = 1 + (Monster(state.domus) and state.domusCharges * second.domusCharge or 0)
		elseif id == state.mimar then
			factor = storms + (state.mimarInside and second.mimarCharges * second.mimarCharge or 0)
		end
	end
	return math.floor(primaryDamage * factor), primaryType, math.floor(secondaryDamage * factor), secondaryType
end
playerDamage:register()

----------------------------------------------------------------------------------------------------
-- Fight
----------------------------------------------------------------------------------------------------

function Fight.stop()
	local state = Fight.state
	if not state then
		return
	end
	Fight.state = nil
	if state.event then
		stopEvent(state.event)
	end
	clearCurse(state)
	removeMinions(state)
	takeAll(state)
	for id in pairs(state.playerIds) do
		local player = Player(id)
		if player then
			player:unregisterEvent("PhosphorusCharges")
		end
	end
end

function Fight.think()
	local state = Fight.state
	if not state then
		return
	end
	local boss = Monster(state.bossId)
	if not boss or (#Zone(state.zoneName):getPlayers() == 0 and not Fight.keepWithoutPlayers) then
		Fight.stop()
		return
	end
	state.event = addEvent(Fight.think, config.tick)

	local time = systemTime()
	if state.room == 1 then
		thinkFirst(state, boss, time)
	elseif state.room == 2 then
		thinkSecond(state, time)
	elseif state.room == 3 then
		thinkThird(state, boss, time)
	end
end

---@param boss Monster
---@param players Player[]
---@param level number difficulty
---@param zone Zone
function Fight.start(boss, players, level, zone)
	Fight.stop()
	local state = {
		bossId = boss:getId(),
		level = level,
		zoneName = zone:getName(),
		playerIds = {},
		minions = {}, -- [id] = true, everything to remove at the end
		items = {}, -- { id, position, ends }
		targets = {}, -- [monster id] = its last target
		room = 1,
		protectors = { alive = {}, returns = {} },
		converted = 0,
		charges = 0,
		nextRival = systemTime() + config.first.start * 1000,
	}
	Fight.state = state
	for _, player in ipairs(players) do
		state.playerIds[player:getId()] = true
		player:registerEvent("PhosphorusCharges")
	end
	boss:registerEvent("PhosphorusHealth")
	boss:immune(true)
	Fight.think()
end
