-- Blood Rage (15.25): a stance of the knight. Grants 30% sword, axe and club fighting and increases the damage taken by 15%.
-- It lasts until it is switched off or replaced by the other stance (see StanceGroup in on_combat_stances.lua).
local combat = Combat()
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_MAGIC_GREEN)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, false)

local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	if not StanceGroup.toggle(creature, "Blood Rage", 2 * 1000) then
		return false
	end
	return combat:execute(creature, variant)
end

spell:name("Blood Rage")
spell:words("utito tempo")
spell:group("support", "virtue") -- 11 is SPELLGROUP_STANCE in the official client (spells.json)
spell:vocation("knight;true", "elite knight;true")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_BLOOD_RAGE)
spell:id(133)
spell:cooldown(2 * 1000)
spell:groupCooldown(2 * 1000, 2 * 1000)
spell:level(20)
spell:mana(20)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)

spell:register()
