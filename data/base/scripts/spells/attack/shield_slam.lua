-- Shield Slam (15.25): hits every adjacent enemy with physical damage based on the defense of the equipped shield.
-- Base power 52. It needs a shield in the left hand.
-- Each enemy hit deals 50% less damage on its next automatic attack (melee or ranged) for up to 10 seconds.
-- The hit is reduced by the "ShieldSlamWeaken" health change event, which every player has (see login.lua).
local SPELL_BASE_POWER = 52
local WEAKEN_DURATION = 10 * 1000

_G.ShieldSlamWeakened = _G.ShieldSlamWeakened or {}

local combat = Combat()
combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_PHYSICALDAMAGE)
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_SHIELD_SLAM)
combat:setParameter(COMBAT_PARAM_BLOCKARMOR, 1)
combat:setArea(createCombatArea(AREA_SQUARE1X1))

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
	if not combat:execute(creature, var) then
		return false
	end
	local expires = systemTime() + WEAKEN_DURATION
	-- the second augment of the Wheel (15.40) makes the weaken 75% instead of 50%
	local percent = creature:upgradeSpellsWOD("Shield Slam") == WHEEL_GRADE_UPGRADED and 75 or 50
	local position = creature:getPosition()
	for _, target in ipairs(Game.getSpectators(position, false, false, 1, 1, 1, 1)) do
		if target ~= creature and (target:isMonster() or (target:isPlayer() and not target:getTile():hasFlag(TILESTATE_PROTECTIONZONE))) then
			_G.ShieldSlamWeakened[target:getId()] = { expires = expires, percent = percent }
		end
	end
	return true
end

spell:group("attack")
spell:id(316)
spell:name("Shield Slam")
spell:words("exori scu")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_OR_RUNE)
spell:level(30)
spell:mana(110)
spell:isPremium(true)
spell:isSelfTarget(true)
spell:cooldown(6 * 1000)
spell:groupCooldown(2 * 1000)

spell:vocation("knight;true", "elite knight;true")
spell:register()

-- Halves the next automatic attack of a weakened creature that hits a player.
local weaken = CreatureEvent("ShieldSlamWeaken")

function weaken.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	if attacker and (origin == ORIGIN_MELEE or origin == ORIGIN_RANGED) then
		local attackerId = attacker:getId()
		local weaken = _G.ShieldSlamWeakened[attackerId]
		if weaken then
			_G.ShieldSlamWeakened[attackerId] = nil
			-- a number is the old format (50%), a table has the percent of the weaken
			local expires = type(weaken) == "table" and weaken.expires or weaken
			local percent = type(weaken) == "table" and weaken.percent or 50
			if expires > systemTime() and primaryType ~= COMBAT_HEALING then
				primaryDamage = math.floor(primaryDamage * (100 - percent) / 100)
				secondaryDamage = math.floor(secondaryDamage * (100 - percent) / 100)
			end
		end
	end
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

weaken:register()
