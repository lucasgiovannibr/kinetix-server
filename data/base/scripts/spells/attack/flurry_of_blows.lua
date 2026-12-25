local SPELL_BASE_POWER = 55

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_PHYSICALDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_WHIRLWIND_BLOW_WHITE)
combat:setParameter(COMBAT_PARAM_BLOCKARMOR, 1)
combat:setParameter(COMBAT_PARAM_USECHARGES, 1)
combat:setArea(createCombatArea(AREA_FLURRY_OF_BLOWS))

local combatExpanded = Combat()
combatExpanded:setParameter(COMBAT_PARAM_TYPE, COMBAT_PHYSICALDAMAGE)
combatExpanded:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_WHIRLWIND_BLOW_WHITE)
combatExpanded:setParameter(COMBAT_PARAM_BLOCKARMOR, 1)
combatExpanded:setParameter(COMBAT_PARAM_USECHARGES, 1)
combatExpanded:setArea(createCombatArea(AREA_FLURRY_OF_BLOWS_EXPANDED))

local function formulaFunction(player, skill, attack, factor)
	local damageHealing = player:calculateFlatDamageHealing()

	local damage = SPELL_BASE_POWER * (skill / 100) * (attack / 10) + damageHealing

	local min = damage - (damage / 10)
	local max = damage + (damage / 10)

	return min, max
end

-- one global function per combat: setCallback takes the global away, so a name can be used only once
function onGetFormulaValues(player, skill, attack, factor)
	return formulaFunction(player, skill, attack, factor)
end

function onGetFormulaValuesExpanded(player, skill, attack, factor)
	return formulaFunction(player, skill, attack, factor)
end

combat:setCallback(CALLBACK_PARAM_SKILLVALUE, "onGetFormulaValues")
combatExpanded:setCallback(CALLBACK_PARAM_SKILLVALUE, "onGetFormulaValuesExpanded")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	local player = creature:getPlayer()
	if player and player:getWheelSpellAdditionalArea("Flurry of Blows") then
		return combatExpanded:execute(creature, var)
	end
	return combat:execute(creature, var)
end

spell:group("attack")
spell:id(287)
spell:name("Flurry of Blows")
spell:words("exori mas pug")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_BERSERK)
spell:level(35)
spell:mana(110)
spell:isPremium(true)
spell:needDirection(true)
spell:cooldown(4 * 1000)
spell:groupCooldown(2 * 1000)

spell:monkSpellType(MonkSpell_Builder)
spell:vocation("monk;true", "exalted monk;true")
spell:register()
