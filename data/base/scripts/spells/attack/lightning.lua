-- Lightning after the Vocation Adjustments Update 2026 (TibiaWiki "Lightning" and "Updates/15.25.3a4a52", announced on
-- June 16, 2026): base power 110 (it was 70), range 7 (it was 5) and it chains to 2 additional targets.
-- ASSUMED(15.40): the official base power formula is not public; the old formula of this script (base power 70) is
-- scaled by 110 / 70. spells.json of the official 15.40 client confirms mean 110 and radius 3 (jump range between
-- targets); its chain effect is EFieldEffectType::CHAIN_LIGHTNING_ENERGY, effect 303 "Chain Effect (Purple)" (TibiaWiki
-- Effects/IDs; purple is the energy colour, as Death Echo Effect (Purple) for Master of Thunder).
local BASE_POWER_SCALE = 110 / 70
local ADDITIONAL_TARGETS = 2
local JUMP_RANGE = 3 -- spells.json radius 3

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_ENERGYDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_ENERGYAREA)
combat:setParameter(COMBAT_PARAM_DISTANCEEFFECT, CONST_ANI_ENERGY)
combat:setParameter(COMBAT_PARAM_CHAIN_EFFECT, CONST_ME_CHAIN_LIGHTNING_ENERGY) -- 303

function onGetFormulaValues(player, level, maglevel)
	local min = player:calculateFlatDamageHealing() + (maglevel * 2.2 + 12) * BASE_POWER_SCALE
	local max = player:calculateFlatDamageHealing() + (maglevel * 3.4 + 21) * BASE_POWER_SCALE
	return -min, -max
end

combat:setCallback(CALLBACK_PARAM_LEVELMAGICVALUE, "onGetFormulaValues")

function canChain(creature, target)
	if target:isNpc() or creature == target or target:getTile():hasFlag(TILESTATE_PROTECTIONZONE) then
		return false
	end
	return true
end

combat:setCallback(CALLBACK_PARAM_CHAINPICKER, "canChain")

-- chain mod of the gems: extra targets (12 at most) and extra range (at most twice the base range)
function getChainValue(creature)
	local targets = ADDITIONAL_TARGETS
	local jumpRange = JUMP_RANGE
	local player = creature:getPlayer()
	if player then
		targets = targets + player:getWheelSpellAdditionalTarget("Lightning")
		jumpRange = math.min(2 * jumpRange, jumpRange + player:getWheelSpellAdditionalRange("Lightning"))
	end
	return math.min(12, targets), jumpRange, false
end

combat:setCallback(CALLBACK_PARAM_CHAINVALUE, "getChainValue")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	return combat:execute(creature, var)
end

spell:group("attack", "special")
spell:id(149)
spell:name("Lightning")
spell:words("exori amp vis")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_LIGHTNING)
spell:level(55)
spell:mana(60)
spell:isPremium(true)
spell:range(7)
spell:needCasterTargetOrDirection(true)
spell:blockWalls(true)
spell:cooldown(8 * 1000)
spell:groupCooldown(2 * 1000, 8 * 1000)

spell:vocation("sorcerer;true", "master sorcerer;true")
spell:register()
