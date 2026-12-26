-- TibiaWiki "Updates/15.25.3a4a52" (Vocation Adjustments Update 2026, June 16) and the spell page: base power 90 -> 115, range 3 -> 7.
-- ASSUMED(15.40): the official base power formula is not public; the previous formula is scaled by the ratio.
local BASE_POWER_SCALE = 115 / 90

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_ICEDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_ICEATTACK)
combat:setParameter(COMBAT_PARAM_DISTANCEEFFECT, CONST_ANI_SMALLICE)

function onGetFormulaValues(player, level, maglevel)
	local min = player:calculateFlatDamageHealing() + ((maglevel * 2.8) + 16) * BASE_POWER_SCALE
	local max = player:calculateFlatDamageHealing() + ((maglevel * 4.4) + 28) * BASE_POWER_SCALE
	return -min, -max
end

combat:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetFormulaValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	return combat:execute(creature, var)
end

spell:group("attack", "special")
spell:id(152)
spell:name("Strong Ice Strike")
spell:words("exori gran frigo")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:impactSound(SOUND_EFFECT_TYPE_SPELL_STRONG_ICE_STRIKE)
spell:level(80)
spell:mana(60)
spell:isPremium(true)
spell:range(7)
spell:needCasterTargetOrDirection(true)
spell:blockWalls(true)
spell:cooldown(8 * 1000)
spell:groupCooldown(2 * 1000, 8 * 1000)

spell:vocation("druid;true", "elder druid;true")
spell:register()
