-- Death Echo (15.25): a 5x5 area of death damage and, one second later, an echo on the same area for 50% of the damage.
-- Base power 75. It is cast at the position chosen by the aiming mode of the client (crosshair, cursor or target feet, see
-- spell_aim.lua) and at the position of the caster when the client sends none.
local SPELL_BASE_POWER = 75
local SECOND_IMPACT_DELAY = 1000
local SECOND_IMPACT_FACTOR = 0.5

local AREA_5X5 = {
	{ 1, 1, 1, 1, 1 },
	{ 1, 1, 1, 1, 1 },
	{ 1, 1, 3, 1, 1 },
	{ 1, 1, 1, 1, 1 },
	{ 1, 1, 1, 1, 1 },
}

local function averageDamage(player, maglevel)
	return player:calculateFlatDamageHealing() + maglevel * (SPELL_BASE_POWER / 26)
end

function onGetDeathEchoFirstValues(player, level, maglevel)
	local average = averageDamage(player, maglevel)
	return -(average * 0.9), -(average * 1.1)
end

function onGetDeathEchoSecondValues(player, level, maglevel)
	local average = averageDamage(player, maglevel) * SECOND_IMPACT_FACTOR
	return -(average * 0.9), -(average * 1.1)
end

local firstImpact = Combat()
firstImpact:setParameter(COMBAT_PARAM_TYPE, COMBAT_DEATHDAMAGE)
firstImpact:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_DEATH_ECHO)
firstImpact:setArea(createCombatArea(AREA_5X5))
firstImpact:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetDeathEchoFirstValues")

local secondImpact = Combat()
secondImpact:setParameter(COMBAT_PARAM_TYPE, COMBAT_DEATHDAMAGE)
secondImpact:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_DEATH_ECHO)
secondImpact:setArea(createCombatArea(AREA_5X5))
secondImpact:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetDeathEchoSecondValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	-- the position comes from the aiming mode chosen in the client (crosshair, cursor or target feet)
	local position = SpellAim and SpellAim.consume(creature, "exevo mort ora") or creature:getPosition()
	local creatureId = creature:getId()
	local target = Variant(position)
	target.instantName = "Death Echo" -- the wheel, the proficiency and the stances find the spell by the name
	if not firstImpact:execute(creature, target) then
		return false
	end
	addEvent(function()
		local caster = Creature(creatureId)
		if caster then
			secondImpact:execute(caster, target)
		end
	end, SECOND_IMPACT_DELAY)
	return true
end

spell:group("attack")
spell:id(310)
spell:name("Death Echo")
spell:words("exevo mort ora")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(120)
spell:mana(150)
spell:isPremium(true)
spell:isSelfTarget(true)
spell:cooldown(6 * 1000)
spell:groupCooldown(2 * 1000)

spell:vocation("sorcerer;true", "master sorcerer;true")
spell:register()
