-- TibiaWiki "Updates/15.25.3a4a52" (Vocation Adjustments Update 2026, June 16) and the spell page: base power 650 -> 2000 (healing).
-- ASSUMED(15.40): the official base power formula is not public; the previous formula is scaled by the ratio.
local BASE_POWER_SCALE = 2000 / 650

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_HEALING)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_MAGIC_BLUE)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, 0)
combat:setParameter(COMBAT_PARAM_DISPEL, CONDITION_PARALYZE)

function onGetFormulaValues(player, level, maglevel)
	local min = (level / 2.5) + (maglevel * 20) * BASE_POWER_SCALE
	local max = (level / 2.5) + (maglevel * 28) * BASE_POWER_SCALE
	return min, max
end

combat:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetFormulaValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	if creature:isPlayer() and var:getNumber() == creature:getId() then
		creature:sendCancelMessage("You can't cast this spell to yourself.")
		creature:getPosition():sendMagicEffect(CONST_ME_POFF)
		return false
	else
		-- Shared Conservation: the stance heals a second party member (on_combat_stances.lua)
		_G.StanceSpellContext = _G.StanceSpellContext or {}
		_G.StanceSpellContext[creature:getId()] = "Nature's Embrace"
		local result = combat:execute(creature, var)
		_G.StanceSpellContext[creature:getId()] = nil
		return result
	end
end

spell:group("healing")
spell:id(242)
spell:name("Nature's Embrace")
spell:words("exura gran sio")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_NATURES_EMBRACE)
spell:level(275)
spell:mana(400)
spell:isPremium(true)
spell:needTarget(true)
spell:cooldown(60 * 1000)
spell:groupCooldown(1 * 1000)
spell:isAggressive(false)
spell:isBlockingWalls(true)
spell:hasParams(true)
spell:hasPlayerNameParam(true)
spell:vocation("druid;true", "elder druid;true")

spell:register()
