-- Fight of Mimar Haffar (Make Believe Quest), on two floors.
-- From the wikis: he is locked in the middle of the lower floor and cannot be hurt. Upstairs, Moonstone Miners drop Moonsilver
-- Crystals; ten of them (10 charges each) fill an Energy Cannon. With both at 100 he is loose and can be hurt for 45 seconds, then
-- everything starts again. Trapped Souls walk about, may become unstable and explode two seconds later for 25% of the maximum health
-- as agony damage, and at last go to the boss, who gets a charge from each one. Only holy damage hurts them; a knight can challenge
-- them and take them to the essence tanks in the north. Moonsilver Custodians leave their cells over time and go for the teleports
-- in the west and in the east. The portal between the floors can be used once every 30 seconds.
-- Difficulty 10: players may switch positions, some minions are faster. 25: the barriers of the cells break more often and custodians
-- explode on death.
-- ASSUMED(15.30): every number in "config" with this mark, because no source gives it.
MimarHaffarFight = MimarHaffarFight or {}
local Fight = MimarHaffarFight

local LOW, UP = Position(34400, 32340, 10), Position(34450, 32340, 9)

local at, between, distance, count = MakeBelieve.at, MakeBelieve.between, MakeBelieve.distance, MakeBelieve.count
local isFree, randomPosition, spawn = MakeBelieve.isFree, MakeBelieve.randomPosition, MakeBelieve.spawn
local stepTo, wander = MakeBelieve.stepTo, MakeBelieve.wander

local config = {
	tick = 500,
	bossPosition = Position(34400, 32338, 10),
	crystal = 54267,
	chargesPerCrystal = 10,
	fullCharge = 100,
	vulnerable = 45, -- seconds
	portalCooldown = 30, -- seconds
	cannons = {
		{ position = at(LOW, -7, 6), empty = 53678, charged = 53680 },
		{ position = at(LOW, 7, 6), empty = 53679, charged = 53681 },
	},
	portals = {
		{ from = at(LOW, 0, 12), to = at(UP, 0, 9) },
		{ from = at(UP, 0, 11), to = at(LOW, 0, 10) },
	},
	soul = {
		every = 12, -- ASSUMED(15.30)
		max = 6, -- ASSUMED(15.30)
		wander = { 15, 30 }, -- seconds before it goes to the boss, ASSUMED(15.30)
		unstableChance = 3, -- percent each second, ASSUMED(15.30)
		fuse = 2,
		radius = 2, -- "small radius", ASSUMED(15.30)
		damage = 0.25,
		step = 1500, -- ms, ASSUMED(15.30)
		challenged = 8, -- seconds it follows who challenged it, ASSUMED(15.30)
		followStep = 1000, -- ms, ASSUMED(15.30)
	},
	bossChargeDamage = 0.05, -- more damage for each charge of the boss, ASSUMED(15.30)
	tanks = { at(LOW, -6, -12), at(LOW, 0, -12), at(LOW, 6, -12) },
	tankRange = 2,
	blessing = { count = 10, every = 3, heal = 0.05 }, -- counter of who took a soul to the tanks, ASSUMED(15.30)
	miners = { amount = 8, respawn = 6 }, -- ASSUMED(15.30)
	custodians = {
		barrier = 14159, -- ASSUMED(15.30): how the barrier looks and where the cells are
		cells = { { x = -5, side = -1 }, { x = 5, side = -1 }, { x = -5, side = 1 }, { x = 5, side = 1 } },
		each = 2, -- ASSUMED(15.30)
		first = 20, -- ASSUMED(15.30)
		every = 40, -- ASSUMED(15.30)
		everyLevel25 = 25, -- ASSUMED(15.30)
		closeAfter = 15, -- ASSUMED(15.30)
		max = 12, -- ASSUMED(15.30)
		step = 1000, -- ms, ASSUMED(15.30)
		teleports = { { near = at(UP, -14, 0), to = at(LOW, -7, 2) }, { near = at(UP, 14, 0), to = at(LOW, 7, 2) } },
		explosion = { radius = 1, damage = 0.15 }, -- ASSUMED(15.30)
	},
	fastMinions = { chance = 40, factor = 0.6 }, -- difficulty 10, ASSUMED(15.30)
	switch = { 20, 35 }, -- seconds between two switches of positions, difficulty 10, ASSUMED(15.30)
}
Fight.config = config

local ICON_BOSS, ICON_CANNON, ICON_BLESSING = "mimar-charges", "cannon-charges", "moon-essence"

local function now()
	return systemTime()
end

----------------------------------------------------------------------------------------------------
-- Cannons and boss
----------------------------------------------------------------------------------------------------

local function placeCannon(state, index, charged)
	local spot = config.cannons[index]
	local old = Monster(state.cannons[index].id or 0)
	if old then
		old:remove()
	end
	local cannon = Game.createMonster(charged and "Charged Cannon" or "Energy Cannon", spot.position, false, true)
	if not cannon then
		return
	end
	cannon:setOutfit({ lookTypeEx = charged and spot.charged or spot.empty })
	cannon:setMoveLocked(true)
	cannon:immune(true)
	if charged then
		cannon:setIcon(ICON_CANNON, CreatureIconCategory_Quests, CreatureIconQuests_RedBall, config.fullCharge)
	end
	state.cannons[index].id = cannon:getId()
end

local function lockBoss(state, boss)
	boss:setMoveLocked(false)
	boss:teleportTo(config.bossPosition)
	config.bossPosition:sendMagicEffect(CONST_ME_TELEPORT)
	boss:setMoveLocked(true)
	boss:immune(true)
	state.vulnerableUntil = nil
	for index in ipairs(config.cannons) do
		state.cannons[index].charges = 0
		placeCannon(state, index, false)
	end
end

local function freeBoss(state, boss)
	state.vulnerableUntil = now() + config.vulnerable * 1000
	for _, cannon in ipairs(config.cannons) do
		cannon.position:sendDistanceEffect(boss:getPosition(), CONST_ANI_ENERGYBALL)
	end
	boss:getPosition():sendMagicEffect(CONST_ME_ENERGYAREA)
	boss:immune(false)
	boss:setMoveLocked(false)
end

---@param cannon Creature the creature that the crystal was used on
---@return boolean used
function Fight.charge(cannon)
	local state = Fight.state
	if not state or state.vulnerableUntil then
		return false
	end
	for index, info in ipairs(state.cannons) do
		if info.id == cannon:getId() then
			if info.charges >= config.fullCharge then
				return false
			end
			info.charges = math.min(config.fullCharge, info.charges + config.chargesPerCrystal)
			cannon:getPosition():sendMagicEffect(CONST_ME_ENERGYHIT)
			if info.charges < config.fullCharge then
				cannon:setIcon(ICON_CANNON, CreatureIconCategory_Quests, CreatureIconQuests_RedBall, info.charges)
				return true
			end
			placeCannon(state, index, true)
			for _, other in ipairs(state.cannons) do
				if other.charges < config.fullCharge then
					return true
				end
			end
			local boss = Monster(state.bossId)
			if boss then
				freeBoss(state, boss)
			end
			return true
		end
	end
	return false
end

----------------------------------------------------------------------------------------------------
-- Trapped Souls
----------------------------------------------------------------------------------------------------

local function isFast(state)
	return state.level >= 10 and math.random(100) <= config.fastMinions.chance
end

function Fight.spawnSoul(state)
	local position = randomPosition(LOW, 14, 11, function(spot)
		return distance(spot, config.bossPosition) >= 8
	end)
	local soul = position and spawn(state, "Trapped Soul", position)
	if not soul then
		return
	end
	soul:setMoveLocked(true)
	local info = { goesAt = now() + between(config.soul.wander), nextStep = 0, nextCheck = now() + 3000, pace = 1 }
	if isFast(state) then
		info.pace = config.fastMinions.factor
		soul:changeSpeed(soul:getBaseSpeed())
	end
	state.souls[soul:getId()] = info
	return soul
end

---@param creature Creature who used Challenge
---@param target Creature
---@return boolean whether the target is a soul of this fight
function Fight.challenge(creature, target)
	local info = Fight.state and target and Fight.state.souls[target:getId()]
	if not info then
		return false
	end
	info.leader = creature:getId()
	info.leaderUntil = now() + config.soul.challenged * 1000
	return true
end

local function bless(state, player)
	state.blessings[player:getId()] = { count = config.blessing.count, nextHeal = now() + config.blessing.every * 1000 }
	player:setIcon(ICON_BLESSING, CreatureIconCategory_Quests, CreatureIconQuests_WhiteCross, config.blessing.count)
end

local function dropSoul(state, soul, effect)
	state.souls[soul:getId()] = nil
	soul:getPosition():sendMagicEffect(effect)
	soul:remove()
end

local function thinkSoul(state, soul, info, boss, time)
	local position = soul:getPosition()
	if info.explodesAt then
		if time >= info.explodesAt then
			MakeBelieve.explode(state, position, config.soul.radius, config.soul.damage)
			dropSoul(state, soul, CONST_ME_AGONY)
		end
		return
	end
	local leader = info.leader and time < info.leaderUntil and Creature(info.leader)
	if leader then
		for _, tank in ipairs(config.tanks) do
			if distance(position, tank) <= config.tankRange then
				bless(state, leader)
				dropSoul(state, soul, CONST_ME_HOLYDAMAGE)
				return
			end
		end
		if time >= info.nextStep and distance(position, leader:getPosition()) > 1 then
			info.nextStep = time + config.soul.followStep * info.pace
			stepTo(soul, leader:getPosition(), 1)
		end
		return
	end
	if distance(position, boss:getPosition()) <= 1 then
		state.bossCharges = state.bossCharges + 1
		boss:setIcon(ICON_BOSS, CreatureIconCategory_Quests, CreatureIconQuests_RedBall, state.bossCharges)
		position:sendDistanceEffect(boss:getPosition(), CONST_ANI_HOLY)
		dropSoul(state, soul, CONST_ME_MAGIC_RED)
		return
	end
	if time >= info.nextCheck then
		info.nextCheck = time + 1000
		if math.random(100) <= config.soul.unstableChance then
			info.explodesAt = time + config.soul.fuse * 1000
			soul:say("The soul is becoming unstable!", TALKTYPE_MONSTER_SAY)
			return
		end
	end
	if time >= info.nextStep then
		info.nextStep = time + config.soul.step * info.pace
		if time >= info.goesAt then
			stepTo(soul, boss:getPosition(), 1)
		else
			wander(soul)
		end
	end
end

----------------------------------------------------------------------------------------------------
-- Moonsilver Custodians
----------------------------------------------------------------------------------------------------

local function setBarrier(cell, closed)
	for x = -1, 1 do
		local position = at(UP, cell.x + x, 12 * cell.side)
		local tile = Tile(position)
		local item = tile and tile:getItemById(config.custodians.barrier)
		if closed and not item then
			Game.createItem(config.custodians.barrier, 1, position)
		elseif not closed and item then
			item:remove()
			position:sendMagicEffect(CONST_ME_BLOCKHIT)
		end
	end
end

local function isCellEmpty(cell)
	for x = -1, 1 do
		for y = 12, 14 do
			local tile = Tile(at(UP, cell.x + x, y * cell.side))
			if tile and tile:getCreatureCount() > 0 then
				return false
			end
		end
	end
	return true
end

local function fillCell(state, index)
	local cell = config.custodians.cells[index]
	setBarrier(cell, true)
	state.cells[index] = { closed = true, inside = {} }
	for i = 1, config.custodians.each do
		local custodian = spawn(state, "Moonsilver Custodian", at(UP, cell.x - 1 + (i - 1) * 2, 13 * cell.side))
		if custodian then
			custodian:setMoveLocked(true)
			if state.level >= 25 then
				custodian:registerEvent("MimarHaffarCustodianDeath")
			end
			state.custodians[custodian:getId()] = { nextStep = 0, pace = isFast(state) and config.fastMinions.factor or 1 }
			table.insert(state.cells[index].inside, custodian:getId())
		end
	end
end

local function thinkCells(state, time)
	if time >= state.nextBreak then
		state.nextBreak = time + (state.level >= 25 and config.custodians.everyLevel25 or config.custodians.every) * 1000
		local closed = {}
		for index, cell in ipairs(state.cells) do
			if cell.closed then
				closed[#closed + 1] = index
			end
		end
		if #closed > 0 then
			local index = closed[math.random(#closed)]
			local cell = state.cells[index]
			cell.closed = false
			cell.closesAt = time + config.custodians.closeAfter * 1000
			setBarrier(config.custodians.cells[index], false)
			for _, id in ipairs(cell.inside) do
				if state.custodians[id] then
					state.custodians[id].loose = true
				end
			end
		end
	end
	for index, cell in ipairs(state.cells) do
		if not cell.closed and time >= cell.closesAt and isCellEmpty(config.custodians.cells[index]) and count(state.custodians) + config.custodians.each <= config.custodians.max then
			fillCell(state, index)
		end
	end
end

local function thinkCustodian(custodian, info, time)
	if not info.loose or info.below or time < info.nextStep then
		return
	end
	info.nextStep = time + config.custodians.step * info.pace
	local position = custodian:getPosition()
	local teleports = config.custodians.teleports
	local goal = distance(position, teleports[1].near) <= distance(position, teleports[2].near) and teleports[1] or teleports[2]
	if distance(position, goal.near) == 0 then
		info.below = true
		custodian:setMoveLocked(false)
		position:sendMagicEffect(CONST_ME_TELEPORT)
		custodian:teleportTo(goal.to)
		goal.to:sendMagicEffect(CONST_ME_TELEPORT)
		if info.pace < 1 then
			custodian:changeSpeed(math.floor(custodian:getBaseSpeed() * 0.5))
		end
		return
	end
	-- the way may be closed by players, magic walls or wild growth: it waits
	stepTo(custodian, goal.near, 0)
end

local custodianDeath = CreatureEvent("MimarHaffarCustodianDeath")
function custodianDeath.onDeath(creature)
	if Fight.state then
		MakeBelieve.explode(Fight.state, creature:getPosition(), config.custodians.explosion.radius, config.custodians.explosion.damage)
	end
	return true
end
custodianDeath:register()

----------------------------------------------------------------------------------------------------
-- Fight
----------------------------------------------------------------------------------------------------

local function thinkMiners(state, time)
	for id in pairs(state.miners) do
		if not Monster(id) then
			state.miners[id] = nil
			table.insert(state.minerReturns, time + config.miners.respawn * 1000)
		end
	end
	for i = #state.minerReturns, 1, -1 do
		if time >= state.minerReturns[i] then
			local position = randomPosition(UP, 13, 9)
			local miner = position and spawn(state, "Moonstone Miner", position)
			if miner then
				table.remove(state.minerReturns, i)
				state.miners[miner:getId()] = true
			end
		end
	end
end

local function thinkBlessings(state, time)
	for id, blessing in pairs(state.blessings) do
		local player = Creature(id)
		if not player then
			state.blessings[id] = nil
		elseif time >= blessing.nextHeal then
			blessing.nextHeal = time + config.blessing.every * 1000
			blessing.count = blessing.count - 1
			player:addHealth(math.floor(player:getMaxHealth() * config.blessing.heal))
			player:getPosition():sendMagicEffect(CONST_ME_MAGIC_BLUE)
			if blessing.count > 0 then
				player:setIcon(ICON_BLESSING, CreatureIconCategory_Quests, CreatureIconQuests_WhiteCross, blessing.count)
			else
				player:removeIcon(ICON_BLESSING)
				state.blessings[id] = nil
			end
		end
	end
end

local function switchPlayers(state)
	local players = MakeBelieve.players(state)
	if #players < 2 then
		return
	end
	local first = table.remove(players, math.random(#players))
	local second = players[math.random(#players)]
	local a, b = first:getPosition(), second:getPosition()
	first:teleportTo(b)
	second:teleportTo(a)
	a:sendMagicEffect(CONST_ME_TELEPORT)
	b:sendMagicEffect(CONST_ME_TELEPORT)
end

function Fight.stop()
	local state = Fight.state
	if not state then
		return
	end
	Fight.state = nil
	if state.event then
		stopEvent(state.event)
	end
	for id in pairs(state.minions) do
		MakeBelieve.removeMonster(id)
	end
	for _, cannon in ipairs(state.cannons) do
		MakeBelieve.removeMonster(cannon.id)
	end
	for id in pairs(state.blessings) do
		local player = Creature(id)
		if player then
			player:removeIcon(ICON_BLESSING)
		end
	end
	for id in pairs(state.playerIds) do
		local player = Player(id)
		if player then
			player:unregisterEvent("MimarHaffarCharges")
		end
	end
	for _, cell in ipairs(config.custodians.cells) do
		setBarrier(cell, false)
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

	local time = now()
	if state.vulnerableUntil and time >= state.vulnerableUntil then
		lockBoss(state, boss)
	end
	-- ASSUMED(15.30): no new souls while the boss can be hurt
	if not state.vulnerableUntil and time >= state.nextSoul then
		state.nextSoul = time + config.soul.every * 1000
		if count(state.souls) < config.soul.max then
			Fight.spawnSoul(state)
		end
	end
	for id, info in pairs(state.souls) do
		local soul = Monster(id)
		if soul then
			thinkSoul(state, soul, info, boss, time)
		else
			state.souls[id] = nil
		end
	end
	thinkCells(state, time)
	for id, info in pairs(state.custodians) do
		local custodian = Monster(id)
		if custodian then
			thinkCustodian(custodian, info, time)
		else
			state.custodians[id] = nil
		end
	end
	thinkMiners(state, time)
	thinkBlessings(state, time)
	if state.level >= 10 and time >= state.nextSwitch then
		state.nextSwitch = time + between(config.switch)
		switchPlayers(state)
	end
end

---@param boss Monster
---@param players Player[]
---@param level number difficulty
---@param zone Zone
function Fight.start(boss, players, level, zone)
	Fight.stop()
	local time = now()
	local state = {
		bossId = boss:getId(),
		level = level,
		zoneName = zone:getName(),
		playerIds = {},
		minions = {}, -- [id] = true, everything to remove at the end
		cannons = { { charges = 0 }, { charges = 0 } },
		bossCharges = 0,
		souls = {},
		miners = {},
		minerReturns = {},
		custodians = {},
		cells = {},
		blessings = {},
		portalUse = {},
		nextSoul = time + config.soul.every * 1000,
		nextBreak = time + config.custodians.first * 1000,
		nextSwitch = time + between(config.switch),
	}
	Fight.state = state
	for _, player in ipairs(players) do
		state.playerIds[player:getId()] = true
		player:registerEvent("MimarHaffarCharges")
	end
	for index in ipairs(config.custodians.cells) do
		fillCell(state, index)
	end
	for _ = 1, config.miners.amount do
		table.insert(state.minerReturns, time)
	end
	lockBoss(state, boss)
	Fight.think()
end

local charges = CreatureEvent("MimarHaffarCharges")
function charges.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	local state = Fight.state
	if state and state.bossCharges > 0 and attacker and attacker:getId() == state.bossId and primaryType ~= COMBAT_HEALING then
		local factor = 1 + state.bossCharges * config.bossChargeDamage
		return primaryDamage * factor, primaryType, secondaryDamage * factor, secondaryType
	end
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end
charges:register()

local crystal = Action()
function crystal.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if type(target) ~= "userdata" or not target:isCreature() or not target:isMonster() or not Fight.charge(target) then
		return false
	end
	item:remove(1)
	return true
end
crystal:id(config.crystal)
crystal:register()

-- The crystals last a short time (see items.xml): it runs from the death of the miner, before somebody loots them.
local crystalLoot = EventCallback("MoonstoneMinerCrystals")
function crystalLoot.monsterPostDropLoot(monster, corpse)
	if monster:getName() ~= "Moonstone Miner" then
		return
	end
	for _, item in ipairs(corpse:getItems(true)) do
		if item:getId() == config.crystal then
			item:decay()
		end
	end
end
crystalLoot:register()

for _, portal in ipairs(config.portals) do
	local enter = MoveEvent()
	function enter.onStepIn(creature, item, position, fromPosition)
		local player = creature:getPlayer()
		if not player then
			return true
		end
		local used = Fight.state and Fight.state.portalUse
		local id = player:getId()
		local wait = used and used[id] and math.ceil((used[id] - now()) / 1000) or 0
		if wait > 0 and not player:getGroup():getAccess() then
			player:teleportTo(fromPosition, true)
			-- ASSUMED(15.30): the text
			player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("You have to wait %d %s to use this portal again.", wait, wait == 1 and "second" or "seconds"))
			return true
		end
		if used then
			used[id] = now() + config.portalCooldown * 1000
		end
		player:teleportTo(portal.to)
		position:sendMagicEffect(CONST_ME_TELEPORT)
		portal.to:sendMagicEffect(CONST_ME_TELEPORT)
		return true
	end
	enter:type("stepin")
	enter:position(portal.from)
	enter:register()
end

-- Challenge and Chivalrous Challenge call this function; a soul follows who challenged it.
if not Fight.challengeCreature then
	Fight.challengeCreature = doChallengeCreature
	function doChallengeCreature(creature, target, ...)
		if Fight.challenge(Creature(creature), Creature(target)) then
			return true
		end
		return Fight.challengeCreature(creature, target, ...)
	end
end
