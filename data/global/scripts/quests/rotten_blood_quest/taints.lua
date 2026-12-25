-- Penalties and bonuses of Bakragore's Taints inside the Rotten Blood areas

local THINK_INTERVAL = 2000
-- ASSUMED(15.40): how often the creatures try the third taint and the pause between two swaps are not public
local SWAP_COOLDOWN = 10
local CONTROL_COOLDOWN = 10
local ELEMENT_CHANCE = 5
local ROOT_CHANCE = 3
local FEAR_CHANCE = 2
local CONTROL_DURATION = 3000

local rootCombat = Combat()
rootCombat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_ROOTS)
local rooted = Condition(CONDITION_ROOTED)
rooted:setParameter(CONDITION_PARAM_TICKS, CONTROL_DURATION)
rootCombat:addCondition(rooted)

local fearCombat = Combat()
fearCombat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_BLUE_GHOST)
local feared = Condition(CONDITION_FEARED)
feared:setParameter(CONDITION_PARAM_TICKS, CONTROL_DURATION)
fearCombat:addCondition(feared)

-- state[player id] = { elapsed, icon, swapUntil, controlUntil }
local state = {}

local function updateIcon(player, data, penalties)
	local icon = RottenBlood.getIcon(penalties)
	if icon == data.icon then
		return
	end
	if data.icon ~= 0 then
		player:removeIconBakragore()
	end
	data.icon = icon
	if icon ~= 0 then
		local condition = Condition(CONDITION_BAKRAGORE, CONDITIONID_DEFAULT, icon, true)
		condition:setParameter(CONDITION_PARAM_TICKS, -1)
		player:addCondition(condition)
	end
end

-- First taint: two seconds after the warning the creature and the player change places, unless the player walked away
local function scheduleSwap(player, monster)
	local position = player:getPosition()
	position:sendMagicEffect(CONST_ME_PURPLETELEPORT)
	addEvent(function(playerId, monsterId)
		local eventPlayer, eventMonster = Player(playerId), Monster(monsterId)
		if not eventPlayer or not eventMonster or eventPlayer:getPosition() ~= position then
			return
		end
		local monsterPosition = eventMonster:getPosition()
		if not RottenBlood.getArea(monsterPosition) then
			return
		end
		eventMonster:teleportTo(position, true)
		eventPlayer:teleportTo(monsterPosition, true)
		position:sendMagicEffect(CONST_ME_TELEPORT)
		monsterPosition:sendMagicEffect(CONST_ME_TELEPORT)
	end, 2000, player:getId(), monster:getId())
end

local function applyPenalties(player, data, penalties)
	if penalties.level < 1 or player:isInGhostMode() or player:getHealth() <= 0 then
		return
	end

	local now = os.time()
	local position = player:getPosition()
	for _, spectator in ipairs(Game.getSpectators(position, false, false, 7, 7, 5, 5)) do
		local monster = spectator:getMonster()
		if monster and not monster:getMaster() and position:isSightClear(monster:getPosition()) then
			local isRegular = RottenBlood.monsters[monster:getName():lower()]
			if isRegular and now >= data.swapUntil and math.random(100) <= (penalties.final and 9 or 6) then
				data.swapUntil = now + SWAP_COOLDOWN
				scheduleSwap(player, monster)
			end

			if penalties.level >= 3 then
				local variant = Variant(player:getId())
				if now >= data.controlUntil then
					if math.random(100) <= ROOT_CHANCE then
						data.controlUntil = now + CONTROL_COOLDOWN
						rootCombat:execute(monster, variant)
					elseif penalties.final and math.random(100) <= FEAR_CHANCE then
						data.controlUntil = now + CONTROL_COOLDOWN
						fearCombat:execute(monster, variant)
					end
				end
				if math.random(100) <= ELEMENT_CHANCE then
					doTargetCombatHealth(monster, player, penalties.area.element, -800, -1200, penalties.area.effect)
					if player:getHealth() <= 0 then
						return
					end
				end
			end
		end
	end
end

local think = EventCallback("PlayerOnThinkRottenBlood")

function think.playerOnThink(player, interval)
	if not player then
		return
	end

	local playerId = player:getId()
	local data = state[playerId]
	if not data then
		data = { elapsed = 0, icon = 0, swapUntil = 0, controlUntil = 0 }
		state[playerId] = data
	end
	data.elapsed = data.elapsed + interval
	if data.elapsed < THINK_INTERVAL then
		return
	end
	data.elapsed = 0

	local penalties = RottenBlood.getPenalties(player)
	updateIcon(player, data, penalties)
	if penalties then
		applyPenalties(player, data, penalties)
	end
end

think:register()

-- Fourth taint: more damage from all sources
local damage = CreatureEvent("RottenBloodTaintDamage")

function damage.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	local player = creature and creature:getPlayer()
	if player and primaryType ~= COMBAT_HEALING then
		local penalties = RottenBlood.getPenalties(player)
		if penalties and penalties.level >= 4 then
			local factor = penalties.final and 1.21 or 1.14
			primaryDamage = math.floor(primaryDamage * factor + 0.5)
			secondaryDamage = math.floor(secondaryDamage * factor + 0.5)
		end
	end
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

damage:register()

-- Second taint, second loot roll and hearts
local loot = EventCallback("MonsterOnDropLootRottenBlood")

function loot.monsterOnDropLoot(monster, corpse)
	local player = Player(corpse:getCorpseOwner())
	if not player or not RottenBlood.monsters[monster:getName():lower()] then
		return
	end
	local penalties = RottenBlood.getPenalties(player)
	if not penalties then
		return
	end

	if penalties.level >= 2 and math.random(100000) <= (penalties.final and 9375 or 6250) then
		local position = monster:getPosition()
		addEvent(function()
			Game.createMonster("Bloodjaw", position, true, true)
			position:sendMagicEffect(CONST_ME_MORTAREA)
		end, 100)
	end

	local taints = RottenBlood.countForBonus(penalties)
	if taints == 0 or not player:canReceiveLoot() then
		return
	end

	if math.random(1000) <= taints * RottenBlood.SECOND_LOOT_PER_TAINT * 10 then
		local monsterType = monster:getType()
		if monsterType then
			corpse:addLoot(monsterType:generateLootRoll({ factor = 1.0, gut = false }, {}, player))
		end
	end

	-- ASSUMED(15.40): the hearts need at least one taint, the chance is not public (0.2% for each taint)
	if penalties.area.heart and math.random(1000) <= taints * 2 then
		corpse:addItem(penalties.area.heart, 1)
	end
end

loot:register()

local login = CreatureEvent("RottenBloodLogin")

function login.onLogin(player)
	player:registerEvent("RottenBloodTaintDamage")
	state[player:getId()] = nil
	RottenBlood.forgetPlayer(player:getId())
	RottenBlood.convertOldTaints(player:getGuid())
	player:giveDecayingDefenderOutfit()
	return true
end

login:register()

local logout = CreatureEvent("RottenBloodLogout")

function logout.onLogout(player)
	state[player:getId()] = nil
	RottenBlood.forgetPlayer(player:getId())
	return true
end

logout:register()

-- The team left the room of Bakragore and he is alive: it failed. The victory is counted at his death, before this.
local bakragoreZone = ZoneEvent(Zone("boss.bakragore"))

function bakragoreZone.afterLeave(zone, creature)
	if not creature:getPlayer() then
		return
	end
	addEvent(function()
		if zone:countPlayers() == 0 then
			RottenBlood.failBakragoreFight()
		end
	end, 1000)
end

bakragoreZone:register()
