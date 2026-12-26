-- Forked Glacier (15.25): chains the target and up to 5 nearby enemies with ice damage. The jump range is 4 sqm
-- from the first target. Base power 90 (patch of July 2026).
local SPELL_BASE_POWER = 90

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_ICEDAMAGE)
combat:setParameter(COMBAT_PARAM_CHAIN_EFFECT, CONST_ME_FORKED_GLACIER)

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
		targets = targets + player:getWheelSpellAdditionalTarget("Forked Glacier")
	end
	return targets, 4, false
end

combat:setCallback(CALLBACK_PARAM_CHAINVALUE, "getChainValue")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	return combat:execute(creature, var)
end

spell:group("attack")
spell:id(317)
spell:name("Forked Glacier")
spell:words("exevo fur frigo")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(90)
spell:mana(180)
spell:isAggressive(true)
spell:isPremium(true)
spell:range(7)
spell:needTarget(true)
spell:cooldown(6 * 1000)
spell:groupCooldown(2 * 1000)

spell:vocation("druid;true", "elder druid;true")
spell:register()
