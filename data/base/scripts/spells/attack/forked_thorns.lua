-- Forked Thorns (15.25): chains the target and up to 5 nearby enemies with earth damage. The jump range is 4 sqm
-- from the first target. Base power 97 (patch of July 2026).
local SPELL_BASE_POWER = 97

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_EARTHDAMAGE)
combat:setParameter(COMBAT_PARAM_CHAIN_EFFECT, CONST_ME_FORKED_THORNS)

function onGetFormulaValues(player, level, maglevel)
	local average = player:calculateFlatDamageHealing() + maglevel * (SPELL_BASE_POWER / 26)
	return -(average * 0.9), -(average * 1.1)
end

combat:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetFormulaValues")

function canChain(creature, target)
	if target:isNpc() or creature == target or target:getTile():hasFlag(TILESTATE_PROTECTIONZONE) then
		return false
	end
	return true
end

combat:setCallback(CALLBACK_PARAM_CHAINPICKER, "canChain")

function getChainValue(creature)
	local targets = 6
	local player = creature:getPlayer()
	if player then
		targets = targets + player:getWheelSpellAdditionalTarget("Forked Thorns")
	end
	return targets, 4, false
end

combat:setCallback(CALLBACK_PARAM_CHAINVALUE, "getChainValue")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	return combat:execute(creature, var)
end

spell:group("attack")
spell:id(318)
spell:name("Forked Thorns")
spell:words("exevo fur tera")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(80)
spell:mana(180)
spell:isAggressive(true)
spell:isPremium(true)
spell:range(7)
spell:needTarget(true)
spell:cooldown(6 * 1000)
spell:groupCooldown(2 * 1000)

spell:vocation("druid;true", "elder druid;true")
spell:register()
