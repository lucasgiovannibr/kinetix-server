-- Shared Conservation (15.25): a stance. Grants +10% self-healing; Heal Friend and Nature's Embrace heal a second target for 30%.
-- The stance toggles _G.ActiveStances[playerId]["Shared Conservation"] and its effect is applied by
-- data/scripts/eventcallbacks/creature/on_combat_stances.lua.
local STANCE_NAME = "Shared Conservation"

local combat = Combat()
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_BLOW_BLUE)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, false)

local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	-- exclusivity and the group cooldown are in on_combat_stances.lua
	if not StanceGroup.toggle(creature, STANCE_NAME, 10 * 1000) then
		return false
	end
	return combat:execute(creature, variant)
end

spell:name("Shared Conservation")
spell:words("utura sio")
spell:group("support", "virtue") -- 11 is SPELLGROUP_STANCE in the official client (spells.json)
spell:vocation("druid;true", "elder druid;true")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:id(309)
spell:cooldown(10 * 1000)
spell:groupCooldown(2 * 1000, 10 * 1000)
spell:level(20)
spell:mana(400)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)
spell:register()
