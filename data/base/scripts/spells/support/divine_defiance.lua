-- Divine Defiance (15.25): a stance. Grants 6% of distance fighting as holy and healing magic level and 12% dodge against non adjacent enemies.
-- The stance toggles _G.ActiveStances[playerId]["Divine Defiance"] and its effect is applied by
-- data/scripts/eventcallbacks/creature/on_combat_stances.lua.
local STANCE_NAME = "Divine Defiance"

local combat = Combat()
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_DIVINE_DEFIANCE)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, false)

local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	-- exclusivity and the group cooldown are in on_combat_stances.lua
	if not StanceGroup.toggle(creature, STANCE_NAME, 10 * 1000) then
		return false
	end
	return combat:execute(creature, variant)
end

spell:name("Divine Defiance")
spell:words("utori hur")
spell:group("support", "virtue") -- 11 is SPELLGROUP_STANCE in the official client (spells.json)
spell:vocation("paladin;true", "royal paladin;true")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:id(314)
spell:cooldown(10 * 1000)
spell:groupCooldown(2 * 1000, 10 * 1000)
spell:level(20)
spell:mana(250)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)
spell:register()
