-- Sharpshooter (15.25): a stance of the paladin. Grants 32% distance fighting (40% until the patch of July 7, 2026).
-- It lasts until it is switched off or replaced by the other stance (see StanceGroup in on_combat_stances.lua).
local combat = Combat()
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_MAGIC_GREEN)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, false)

local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	if not StanceGroup.toggle(creature, "Sharpshooter", 10 * 1000) then
		return false
	end
	return combat:execute(creature, variant)
end

spell:name("Sharpshooter")
spell:words("utori con")
spell:group("support", "virtue") -- 11 is SPELLGROUP_STANCE in the official client (spells.json)
spell:vocation("paladin;true", "royal paladin;true")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_SHARPSHOOTER)
spell:id(313)
spell:cooldown(10 * 1000)
spell:groupCooldown(2 * 1000, 10 * 1000)
spell:level(20)
spell:mana(250)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)

spell:register()
