-- Shield Bash (15.25): hits the target with physical damage based on the defense of the equipped shield and reduces
-- the damage of its next automatic attack by 50% (the same weaken of Shield Slam, see shield_slam.lua). Base power 55.
-- It needs a shield in the left hand.
local SPELL_BASE_POWER = 55
local WEAKEN_DURATION = 10 * 1000

_G.ShieldSlamWeakened = _G.ShieldSlamWeakened or {}

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_PHYSICALDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_SHIELD_SLAM)
combat:setParameter(COMBAT_PARAM_BLOCKARMOR, 1)

local function equippedShield(player)
	local item = player:getSlotItem(CONST_SLOT_LEFT)
	if item and item:getType():getWeaponType() == WEAPON_SHIELD then
		return item
	end
	return nil
end

function onGetFormulaValues(player, skill, attack, factor)
	local shield = equippedShield(player)
	local defense = shield and shield:getType():getDefense() or 0
	local shielding = player:getEffectiveSkillLevel(SKILL_SHIELD)
	local damage = SPELL_BASE_POWER * (shielding / 100) * (defense / 10) + player:calculateFlatDamageHealing()
	return -(damage - damage / 10), -(damage + damage / 10)
end

combat:setCallback(CALLBACK_PARAM_SKILLVALUE, "onGetFormulaValues")

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	if not equippedShield(creature) then
		creature:sendCancelMessage("You need to wield a shield to use this spell.")
		creature:getPosition():sendMagicEffect(CONST_ME_POFF)
		return false
	end
	local target = creature:getTarget()
	if not combat:execute(creature, var) then
		return false
	end
	if target and (target:isMonster() or target:isPlayer()) then
		_G.ShieldSlamWeakened[target:getId()] = systemTime() + WEAKEN_DURATION
	end
	return true
end

spell:group("attack")
spell:id(315)
spell:name("Shield Bash")
spell:words("exori ico scu")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(18)
spell:mana(30)
spell:isAggressive(true)
spell:isPremium(true)
spell:range(1)
spell:needTarget(true)
spell:cooldown(4 * 1000)
spell:groupCooldown(2 * 1000)
spell:vocation("knight;true", "elite knight;true")
spell:register()
