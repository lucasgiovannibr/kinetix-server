local combatGrenade = Combat()
combatGrenade:setParameter(COMBAT_PARAM_TYPE, COMBAT_HOLYDAMAGE)
combatGrenade:setArea(createCombatArea(AREA_CIRCLE2X2))
combatGrenade:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_HOLYDAMAGE)

function onGetFormulaValues(player, level, maglevel)
	local min = player:calculateFlatDamageHealing() + (maglevel * 4)
	local max = player:calculateFlatDamageHealing() + (maglevel * 6)

	local grade = player:upgradeSpellsWOD("Divine Grenade")

	local multiplier = 1.0
	if grade ~= WHEEL_GRADE_NONE then
		local multiplierByGrade = { 1.3, 1.6, 2.0 }
		multiplier = multiplierByGrade[grade]
	end

	min = min * multiplier
	max = max * multiplier

	return -min, -max
end

combatGrenade:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetFormulaValues")

local explodeGrenade = function(position, playerId)
	local tile = Tile(position)
	if not tile then
		return
	end

	local player = Player(playerId)
	if not player then
		return
	end

	local var = {}
	var.instantName = "Divine Grenade"
	var.runeName = ""
	var.type = 2 -- VARIANT_POSITION
	var.pos = position
	combatGrenade:execute(player, var)
end

local function removeGrenadeEffect(position)
	position:removeMagicEffect(CONST_ME_DIVINE_GRENADE)
end

-- 15.40: the grenade is planted where the aiming mode of the client says (crosshair, cursor or the feet of the target, see
-- spell_aim.lua), within 4 sqm of the caster; without an aim it goes to the target (or to the caster)
local function grenadePosition(creature)
	local origin = creature:getPosition()
	local aimed = SpellAim and SpellAim.consume(creature, "exevo tempo mas san")
	if aimed and (aimed.x ~= origin.x or aimed.y ~= origin.y or aimed.z ~= origin.z) then
		return origin:getWithinRange(aimed, 4)
	end
	local target = creature:getTarget()
	if target then
		return origin:getWithinRange(target:getPosition(), 4)
	end
	return origin
end

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	if not creature or not creature:isPlayer() then
		return false
	end

	local grade = creature:revelationStageWOD("Divine Grenade")

	if grade == 0 then
		creature:sendCancelMessage("You cannot cast this spell")
		creature:getPosition():sendMagicEffect(CONST_ME_POFF)
		return false
	end

	local cooldownByGrade = { 26, 20, 14 }
	local cooldown = cooldownByGrade[grade]

	local position = grenadePosition(creature)
	addEvent(explodeGrenade, 3000, position, creature:getId())
	addEvent(removeGrenadeEffect, 3000, position)
	position:sendMagicEffect(CONST_ME_DIVINE_GRENADE)
	local condition = Condition(CONDITION_SPELLCOOLDOWN, CONDITIONID_DEFAULT, 258)
	condition:setTicks((cooldown * 1000) / configManager.getFloat(configKeys.RATE_SPELL_COOLDOWN))
	creature:addCondition(condition)
	return true
end

spell:group("attack")
spell:id(258)
spell:name("Divine Grenade")
spell:words("exevo tempo mas san")
spell:level(0) -- official spells.json: no level, the Wheel of Destiny unlocks it (needLearn)
spell:mana(160)
spell:isPremium(true)
spell:range(7)
spell:needTarget(false)
spell:blockWalls(true)
spell:cooldown(1000) -- Cooldown is calculated on the casting
spell:groupCooldown(2 * 1000)
spell:needLearn(true)
spell:vocation("paladin;true", "royal paladin;true")
spell:register()
