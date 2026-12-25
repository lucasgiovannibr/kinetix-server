-- Aura of Exposed Weakness (15.25): a stance. Spells, runes and auto attacks apply Expose Weakness (+8% elemental pierce) to their targets.
-- The stance toggles _G.ActiveStances[playerId]["Aura of Exposed Weakness"] and its effect is applied by
-- data/scripts/eventcallbacks/creature/on_combat_stances.lua.
local STANCE_NAME = "Aura of Exposed Weakness"

local combat = Combat()
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_BLOW_GREEN)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, false)

local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	-- exclusivity and the group cooldown are in on_combat_stances.lua
	if not StanceGroup.toggle(creature, STANCE_NAME, 30 * 1000) then
		return false
	end
	return combat:execute(creature, variant)
end

spell:name("Aura of Exposed Weakness")
spell:words("exori moe tempo")
spell:group("support", "crippling")
spell:vocation("sorcerer;true", "master sorcerer;true")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:id(312)
spell:cooldown(30 * 1000)
spell:groupCooldown(2 * 1000, 30 * 1000)
spell:level(175)
spell:mana(1500)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)
spell:register()
