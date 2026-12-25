-- Thousand Fist Blows (15.25): a builder spell that hits the target and the area around it with physical damage, scales
-- with the weapon and fist fighting. Base power 62. 15.40: it is a crosshair spell in the official spells.json (cast at the
-- crosshair, the cursor, the target or the caster); without a target it hits around the caster.
-- The aimed position (or the target) can be up to 7 tiles away (observed by the user in the official game, 2026-12-05, and
-- confirmed for this spell; it was 1 before)
local SPELL_RANGE = 7
local SPELL_BASE_POWER = 62

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_PHYSICALDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_THOUSAND_FIST_BLOWS)
combat:setArea(createCombatArea(AREA_CIRCLE3X3))

function onGetFormulaValues(player, skill, attack, factor)
	local damage = SPELL_BASE_POWER * (skill / 100) * (attack / 10) + player:calculateFlatDamageHealing()
	return -(damage - damage / 10), -(damage + damage / 10)
end

combat:setCallback(CALLBACK_PARAM_SKILLVALUE, "onGetFormulaValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	-- 15.40: cast where the Target Options of the client say (crosshair, cursor, target or the caster), see spell_aim.lua
	local position, reason = SpellAim.areaPosition(creature, "exori mas amp pug", SPELL_RANGE)
	if not position then
		creature:sendCancelMessage(reason)
		creature:getPosition():sendMagicEffect(CONST_ME_POFF)
		return false
	end
	local target = Variant(position)
	target.instantName = "Thousand Fist Blows" -- the wheel and the proficiency find the spell by the name
	return combat:execute(creature, target)
end

spell:group("attack")
spell:id(301)
spell:name("Thousand Fist Blows")
spell:words("exori mas amp pug")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(120)
spell:mana(145)
spell:isAggressive(true)
spell:isPremium(true)
spell:needTarget(false)
spell:cooldown(8 * 1000)
spell:groupCooldown(2 * 1000)
spell:monkSpellType(MonkSpell_Builder)
spell:vocation("monk;true", "exalted monk;true")
spell:register()
