-- Ethereal Barrage (15.25): hits the target and the area around it with physical damage, scales with distance fighting.
-- Base power 40, same area as the Diamond Arrow.
-- 15.40: a crosshair spell in the official spells.json: cast at the crosshair, the cursor, the target or the caster
-- (without a target it hits around the caster).
-- The aimed position (or the target) can be up to 7 tiles away (observed by the user in the official game, 2026-12-05)
local SPELL_RANGE = 7
local SPELL_BASE_POWER = 40

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_PHYSICALDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_ETHEREAL_BARRAGE)
combat:setParameter(COMBAT_PARAM_DISTANCEEFFECT, CONST_ANI_ETHEREALSPEAR)
combat:setParameter(COMBAT_PARAM_BLOCKARMOR, 1)
combat:setArea(createCombatArea({
	{ 0, 1, 1, 1, 0 },
	{ 1, 1, 1, 1, 1 },
	{ 1, 1, 3, 1, 1 },
	{ 1, 1, 1, 1, 1 },
	{ 0, 1, 1, 1, 0 },
}))

function onGetFormulaValues(player, skill, attack, factor)
	local damage = SPELL_BASE_POWER * (skill / 100) * (attack / 10) + player:calculateFlatDamageHealing()
	return -(damage - damage / 10), -(damage + damage / 10)
end

combat:setCallback(CALLBACK_PARAM_SKILLVALUE, "onGetFormulaValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	-- 15.40: cast where the Target Options of the client say (crosshair, cursor, target or the caster), see spell_aim.lua
	local position, reason = SpellAim.areaPosition(creature, "exori dir moe", SPELL_RANGE)
	if not position then
		creature:sendCancelMessage(reason)
		creature:getPosition():sendMagicEffect(CONST_ME_POFF)
		return false
	end
	local target = Variant(position)
	target.instantName = "Ethereal Barrage" -- the wheel and the proficiency find the spell by the name
	return combat:execute(creature, target)
end

spell:group("attack")
spell:id(303)
spell:name("Ethereal Barrage")
spell:words("exori dir moe")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(60)
spell:mana(135)
spell:isPremium(true)
spell:needTarget(false)
spell:needWeapon(true)
spell:cooldown(4 * 1000)
spell:groupCooldown(2 * 1000)

spell:vocation("paladin;true", "royal paladin;true")
spell:register()
