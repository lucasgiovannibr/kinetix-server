-- Master of Decay (15.25): a stance. Increases the critical extra damage of natural death spells by 30% and turns the next non-death spell into death.
-- The stance toggles _G.ActiveStances[playerId]["Master of Decay"] and its effect is applied by
-- data/scripts/eventcallbacks/creature/on_combat_stances.lua.
local STANCE_NAME = "Master of Decay"

local combat = Combat()
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_BLOW_WHITE)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, false)

local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	-- exclusivity and the group cooldown are in on_combat_stances.lua
	if not StanceGroup.toggle(creature, STANCE_NAME, 30 * 1000) then
		return false
	end
	return combat:execute(creature, variant)
end

spell:name("Master of Decay")
spell:words("uteta mort")
spell:group("support", "virtue") -- 11 is SPELLGROUP_STANCE in the official client (spells.json)
spell:vocation("sorcerer;true", "master sorcerer;true")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:id(306)
spell:cooldown(30 * 1000)
spell:groupCooldown(2 * 1000, 30 * 1000)
spell:level(20)
spell:mana(400)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)
spell:register()
