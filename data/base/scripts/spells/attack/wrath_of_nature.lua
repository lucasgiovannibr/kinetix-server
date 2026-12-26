-- TibiaWiki "Updates/15.25.3a4a52" (Vocation Adjustments Update 2026, June 16) and the spell page: base power 150 -> 175 ("more consistent" damage: spread not published).
-- ASSUMED(15.40): the official base power formula is not public; the previous formula is scaled by the ratio.
local BASE_POWER_SCALE = 175 / 150

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_EARTHDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_SMALLPLANTS)
combat:setArea(createCombatArea(AREA_CIRCLE6X6))

function onGetFormulaValues(player, level, maglevel)
	local min = player:calculateFlatDamageHealing() + (maglevel * 5) * BASE_POWER_SCALE
	local max = player:calculateFlatDamageHealing() + (maglevel * 10) * BASE_POWER_SCALE
	return -min, -max
end

combat:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetFormulaValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	return combat:execute(creature, var)
end

spell:group("attack", "focus")
spell:id(56)
spell:name("Wrath of Nature")
spell:words("exevo gran mas tera")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_WRATH_OF_NATURE)
spell:level(55)
spell:mana(700)
spell:isPremium(true)
spell:isSelfTarget(true)
spell:cooldown(40 * 1000)
spell:groupCooldown(4 * 1000, 40 * 1000)

spell:vocation("druid;true", "elder druid;true")
spell:register()
