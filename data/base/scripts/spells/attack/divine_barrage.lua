-- Divine Barrage (15.25): hits the target and the area around it with holy damage, scales with magic level.
-- Base power 130, same area as the Diamond Arrow.
-- 15.40: a crosshair spell in the official spells.json: cast at the crosshair, the cursor, the target or the caster
-- (without a target it hits around the caster).
-- The aimed position (or the target) can be up to 7 tiles away (observed by the user in the official game, 2026-12-05)
local SPELL_RANGE = 7
local SPELL_BASE_POWER = 130

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_HOLYDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_DIVINE_BARRAGE)
combat:setParameter(COMBAT_PARAM_DISTANCEEFFECT, CONST_ANI_SMALLHOLY)
combat:setArea(createCombatArea({
	{ 0, 1, 1, 1, 0 },
	{ 1, 1, 1, 1, 1 },
	{ 1, 1, 3, 1, 1 },
	{ 1, 1, 1, 1, 1 },
	{ 0, 1, 1, 1, 0 },
}))

-- The magic damage model of the new spells: an average of base power / 26 for each magic level.
function onGetFormulaValues(player, level, maglevel)
	local average = player:calculateFlatDamageHealing() + maglevel * (SPELL_BASE_POWER / 26)
	return -(average * 0.9), -(average * 1.1)
end

combat:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetFormulaValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	-- 15.40: cast where the Target Options of the client say (crosshair, cursor, target or the caster), see spell_aim.lua
	local position, reason = SpellAim.areaPosition(creature, "exori dir san", SPELL_RANGE)
	if not position then
		creature:sendCancelMessage(reason)
		creature:getPosition():sendMagicEffect(CONST_ME_POFF)
		return false
	end
	local target = Variant(position)
	target.instantName = "Divine Barrage" -- the wheel and the proficiency find the spell by the name
	return combat:execute(creature, target)
end

spell:group("attack")
spell:id(302)
spell:name("Divine Barrage")
spell:words("exori dir san")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(70)
spell:mana(175)
spell:isPremium(true)
spell:needTarget(false)
spell:cooldown(4 * 1000)
spell:groupCooldown(2 * 1000)

spell:vocation("paladin;true", "royal paladin;true")
spell:register()
