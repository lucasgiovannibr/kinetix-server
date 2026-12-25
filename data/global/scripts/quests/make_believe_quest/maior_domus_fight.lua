-- Fight of Maior Domus (Make Believe Quest).
-- From the wikis: with the yellow shield each hit heals him by about 23,000. Killing Moonsilver Guardians charges the plates: 20 of
-- those that suffered most from knights or monks for the west one, 30 of those of the other vocations for the east one, and both for
-- the south one. Then the guardians vanish. Who steps on a charged plate opens it: he can be hurt for 20 seconds, everybody on the
-- plate gets 20 more in the skills, and a random character is powerless for 8 seconds, is healed a little each second and explodes at
-- the end, which can hurt him. When the time is over he goes back to the middle, and another plate only opens when nobody stands on a
-- used one. After the three, everything starts again.
-- Difficulty 10: guardians appear around the plates, two curses at once with a larger explosion, who enters a plate is rooted.
-- 25: guardians explode on death, who enters a charged plate loses a share of the health.
-- The guardians show both counters (seen in pictures of the fight). One site says that the numbers have to be exact and that the last
-- hit counts; the wiki says 20 or more, 30 or more and the most damage, and it is what this script does.
-- ASSUMED(15.30): every number in "config" with this mark, because no source gives it.
MaiorDomusFight = MaiorDomusFight or {}
local Fight = MaiorDomusFight

local CENTER = Position(34400, 32390, 4)

local config = {
	tick = 500,
	bossPosition = CENTER,
	shieldHeal = 23000,
	vulnerable = 20, -- seconds
	needs = { west = 20, east = 30 },
	plates = {
		west = MakeBelieve.at(CENTER, -10, 0),
		east = MakeBelieve.at(CENTER, 10, 0),
		south = MakeBelieve.at(CENTER, 0, 9),
	},
	plateGround = { empty = 53823, charged = 53832 }, -- first of the nine pieces of each
	guardians = {
		amount = 8, -- ASSUMED(15.30)
		respawn = 4, -- seconds, ASSUMED(15.30)
		healEvery = { 4, 7 }, -- seconds, ASSUMED(15.30)
		heal = { 600, 1200 }, -- ASSUMED(15.30)
		healRadius = 3, -- ASSUMED(15.30)
		explosion = { radius = 1, damage = 0.1 }, -- difficulty 25, ASSUMED(15.30)
	},
	curse = {
		seconds = 8,
		heal = 1000,
		radius = 2, -- ASSUMED(15.30)
		radiusLevel10 = 3, -- ASSUMED(15.30)
		damage = 15000, -- to the boss, ASSUMED(15.30)
	},
	skillBonus = 20,
	rootTime = 3, -- seconds, difficulty 10, ASSUMED(15.30)
	plateDamage = 0.15, -- share of the maximum health, difficulty 25, ASSUMED(15.30)
}
Fight.config = config

local ICON_SHIELD, ICON_WEST, ICON_EAST, ICON_CURSE, ICON_PLATE = "domus-shield", "plate-west", "plate-east", "domus-curse", "plate-skill"
local PLATE_NAMES = { "west", "east", "south" }

local bonus = Condition(CONDITION_ATTRIBUTES, CONDITIONID_COMBAT)
bonus:setParameter(CONDITION_PARAM_SUBID, 2815)
bonus:setParameter(CONDITION_PARAM_TICKS, -1)
-- ASSUMED(15.30): "+20 skill bonus" is for every fighting skill and for the magic level
for _, parameter in ipairs({ CONDITION_PARAM_SKILL_FIST, CONDITION_PARAM_SKILL_MELEE, CONDITION_PARAM_SKILL_DISTANCE, CONDITION_PARAM_SKILL_SHIELD, CONDITION_PARAM_STAT_MAGICPOINTS }) do
	bonus:setParameter(parameter, config.skillBonus)
end

local rooted = Condition(CONDITION_ROOTED)
rooted:setParameter(CONDITION_PARAM_TICKS, config.rootTime * 1000)

local powerless = Condition(CONDITION_POWERLESS)
powerless:setParameter(CONDITION_PARAM_TICKS, config.curse.seconds * 1000)

local function setPlate(name, charged)
	local first = charged and config.plateGround.charged or config.plateGround.empty
	for i = 0, 8 do
		local tile = Tile(MakeBelieve.at(config.plates[name], i % 3 - 1, math.floor(i / 3) - 1))
		local ground = tile and tile:getGround()
		if ground and ground:getId() ~= first + i then
			ground:transform(first + i)
		end
	end
end

local function plateAt(position)
	for name, center in pairs(config.plates) do
		if MakeBelieve.distance(position, center) <= 1 then
			return name
		end
	end
	return nil
end

----------------------------------------------------------------------------------------------------
-- Guardians and charges
----------------------------------------------------------------------------------------------------

local function showCharges(state, guardian)
	if state.charges.east > 0 then
		guardian:setIcon(ICON_EAST, CreatureIconCategory_Quests, CreatureIconQuests_Fire, state.charges.east)
	end
	if state.charges.west > 0 then
		guardian:setIcon(ICON_WEST, CreatureIconCategory_Quests, CreatureIconQuests_BlueShield, state.charges.west)
	end
end

local function startPlates(state)
	state.phase = 2
	for id in pairs(state.guardians) do
		local guardian = Monster(id)
		if guardian then
			guardian:getPosition():sendMagicEffect(CONST_ME_POFF)
			guardian:remove()
		end
	end
	state.guardians = {}
	state.returns = {}
end

---@param side string "west" or "east"
function Fight.addCharge(side)
	local state = Fight.state
	if not state or state.phase ~= 1 or state.charges[side] >= config.needs[side] then
		return
	end
	state.charges[side] = state.charges[side] + 1
	if state.charges[side] == config.needs[side] then
		state.plates[side] = "charged"
		setPlate(side, true)
	end
	if state.plates.west == "charged" and state.plates.east == "charged" then
		state.plates.south = "charged"
		setPlate("south", true)
		-- not inside the death of the guardian that brought the last charge
		addEvent(function()
			if Fight.state == state and state.phase == 1 then
				startPlates(state)
			end
		end, 100)
		return
	end
	for id in pairs(state.guardians) do
		local guardian = Monster(id)
		if guardian then
			showCharges(state, guardian)
		end
	end
end

local function guardianPosition(state)
	if state.level >= 10 then
		local plate = config.plates[PLATE_NAMES[math.random(#PLATE_NAMES)]]
		return MakeBelieve.randomPosition(plate, 3, 3)
	end
	return MakeBelieve.randomPosition(CENTER, 8, 7)
end

local function thinkGuardians(state, time)
	for id, info in pairs(state.guardians) do
		local guardian = Monster(id)
		if not guardian then
			state.guardians[id] = nil
			table.insert(state.returns, time + config.guardians.respawn * 1000)
		elseif time >= info.nextHeal then
			info.nextHeal = time + MakeBelieve.between(config.guardians.healEvery)
			local center = guardian:getPosition()
			MakeBelieve.areaEffect(center, config.guardians.healRadius, CONST_ME_MAGIC_BLUE)
			for otherId in pairs(state.guardians) do
				local other = Monster(otherId)
				if other and MakeBelieve.reaches(center, config.guardians.healRadius, other:getPosition()) then
					other:addHealth(math.random(config.guardians.heal[1], config.guardians.heal[2]))
				end
			end
		end
	end
	for i = #state.returns, 1, -1 do
		if time >= state.returns[i] then
			local position = guardianPosition(state)
			local guardian = position and MakeBelieve.spawn(state, "Moonsilver Guardian", position)
			if guardian then
				table.remove(state.returns, i)
				guardian:registerEvent("MaiorDomusGuardianDeath")
				state.guardians[guardian:getId()] = { nextHeal = time + MakeBelieve.between(config.guardians.healEvery) }
				showCharges(state, guardian)
			end
		end
	end
end

local guardianDeath = CreatureEvent("MaiorDomusGuardianDeath")
function guardianDeath.onDeath(creature, corpse, killer, mostDamageKiller)
	local state = Fight.state
	if not state then
		return true
	end
	if state.level >= 25 then
		MakeBelieve.explode(state, creature:getPosition(), config.guardians.explosion.radius, config.guardians.explosion.damage)
	end
	local who = mostDamageKiller or killer
	if who and who:getMaster() then
		who = who:getMaster()
	end
	local player = who and who:getPlayer()
	if player then
		local vocation = player:getVocation():getBaseId()
		Fight.addCharge((vocation == VOCATION.BASE_ID.KNIGHT or vocation == VOCATION.BASE_ID.MONK) and "west" or "east")
	end
	return true
end
guardianDeath:register()

----------------------------------------------------------------------------------------------------
-- Boss, curse and plates
----------------------------------------------------------------------------------------------------

local function shieldBoss(state, boss)
	state.vulnerableUntil = nil
	boss:setIcon(ICON_SHIELD, CreatureIconCategory_Quests, CreatureIconQuests_YellowShield)
end

local function startGuardians(state, time)
	state.phase = 1
	state.charges = { west = 0, east = 0 }
	state.plates = { west = "empty", east = "empty", south = "empty" }
	for _, name in ipairs(PLATE_NAMES) do
		setPlate(name, false)
	end
	for _ = 1, config.guardians.amount do
		table.insert(state.returns, time)
	end
end

local function curse(state, time)
	local players = {}
	for _, player in ipairs(MakeBelieve.players(state)) do
		if not state.cursed[player:getId()] then
			players[#players + 1] = player
		end
	end
	for _ = 1, state.level >= 10 and 2 or 1 do
		if #players == 0 then
			return
		end
		local player = table.remove(players, math.random(#players))
		state.cursed[player:getId()] = { count = config.curse.seconds, nextTick = time + 1000 }
		player:addCondition(powerless)
		player:setIcon(ICON_CURSE, CreatureIconCategory_Quests, CreatureIconQuests_Energy, config.curse.seconds)
	end
end

local function clearCurse(state, id)
	state.cursed[id] = nil
	local player = Creature(id)
	if player then
		player:removeIcon(ICON_CURSE)
		player:removeCondition(CONDITION_POWERLESS)
	end
end

local function thinkCurses(state, boss, time)
	for id, info in pairs(state.cursed) do
		local player = Creature(id)
		if not player or player:getHealth() <= 0 or not state.present[id] then
			clearCurse(state, id)
		elseif time >= info.nextTick then
			info.nextTick = info.nextTick + 1000
			info.count = info.count - 1
			player:addHealth(config.curse.heal)
			if info.count > 0 then
				player:setIcon(ICON_CURSE, CreatureIconCategory_Quests, CreatureIconQuests_Energy, info.count)
			else
				clearCurse(state, id)
				local center = player:getPosition()
				local radius = state.level >= 10 and config.curse.radiusLevel10 or config.curse.radius
				MakeBelieve.areaEffect(center, radius, CONST_ME_ENERGYAREA)
				-- ASSUMED(15.30): it does not hurt the other characters
				if state.vulnerableUntil and MakeBelieve.reaches(center, radius, boss:getPosition()) then
					doTargetCombatHealth(player, boss, COMBAT_ENERGYDAMAGE, -config.curse.damage, -config.curse.damage, CONST_ME_ENERGYHIT)
				end
			end
		end
	end
end

local function leavePlate(player)
	player:removeCondition(CONDITION_ATTRIBUTES, CONDITIONID_COMBAT, 2815)
	player:removeIcon(ICON_PLATE)
end

local function thinkPlates(state, boss, time)
	local usedIsFree = true
	local present = {}
	local on = {}
	for _, player in ipairs(MakeBelieve.players(state)) do
		local id = player:getId()
		present[id] = true
		local name = plateAt(player:getPosition())
		if name then
			on[id] = name
			if state.plates[name] == "used" then
				usedIsFree = false
			end
			if state.onPlate[id] ~= name then
				if state.level >= 10 then
					player:addCondition(rooted)
				end
				if state.level >= 25 and state.plates[name] == "charged" then
					MakeBelieve.agony(player, config.plateDamage)
				end
			end
		end
	end
	state.onPlate, state.present = on, present

	if state.phase == 2 and not state.vulnerableUntil and usedIsFree then
		for _, name in pairs(on) do
			if state.plates[name] == "charged" then
				state.plates[name] = "open"
				state.open = name
				state.vulnerableUntil = time + config.vulnerable * 1000
				boss:setIcon(ICON_SHIELD, CreatureIconCategory_Quests, CreatureIconQuests_WhiteCross)
				boss:getPosition():sendMagicEffect(CONST_ME_BLOCKHIT)
				curse(state, time)
				break
			end
		end
	end

	-- ASSUMED(15.30): the bonus is only for the plate that is open
	for id, name in pairs(on) do
		if state.plates[name] == "open" and not state.bonus[id] then
			local player = Creature(id)
			state.bonus[id] = true
			player:addCondition(bonus)
			player:setIcon(ICON_PLATE, CreatureIconCategory_Quests, CreatureIconQuests_RedShield)
		end
	end
	for id in pairs(state.bonus) do
		if not on[id] or state.plates[on[id]] ~= "open" then
			state.bonus[id] = nil
			local player = Creature(id)
			if player then
				leavePlate(player)
			end
		end
	end
end

local function closePlate(state, boss, time)
	boss:teleportTo(config.bossPosition)
	config.bossPosition:sendMagicEffect(CONST_ME_TELEPORT)
	shieldBoss(state, boss)
	state.plates[state.open] = "used"
	setPlate(state.open, false)
	state.open = nil
	for _, name in ipairs(PLATE_NAMES) do
		if state.plates[name] ~= "used" then
			return
		end
	end
	startGuardians(state, time)
end

local shield = CreatureEvent("MaiorDomusShield")
function shield.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	local state = Fight.state
	if state and creature:getId() == state.bossId and not state.vulnerableUntil and primaryType ~= COMBAT_HEALING then
		return config.shieldHeal, COMBAT_HEALING, 0, COMBAT_NONE
	end
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end
shield:register()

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
	for id in pairs(state.minions) do
		MakeBelieve.removeMonster(id)
	end
	for id in pairs(state.cursed) do
		clearCurse(state, id)
	end
	for id in pairs(state.bonus) do
		local player = Creature(id)
		if player then
			leavePlate(player)
		end
	end
	for _, name in ipairs(PLATE_NAMES) do
		setPlate(name, false)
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
	if state.vulnerableUntil and time >= state.vulnerableUntil then
		closePlate(state, boss, time)
	end
	if state.phase == 1 then
		thinkGuardians(state, time)
	end
	thinkPlates(state, boss, time)
	thinkCurses(state, boss, time)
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
		minions = {},
		guardians = {}, -- [id] = { nextHeal }
		returns = {}, -- when each missing guardian comes back
		cursed = {}, -- [player id] = { count, nextTick }
		bonus = {}, -- [player id] = true
		onPlate = {}, -- [player id] = name of the plate
		present = {}, -- [player id] = true
	}
	Fight.state = state
	boss:registerEvent("MaiorDomusShield")
	shieldBoss(state, boss)
	startGuardians(state, systemTime())
	Fight.think()
end
