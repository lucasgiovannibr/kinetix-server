-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Life, strength and conditions of creatures and players, with the names of
-- Canary.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old, all = classes.old, classes.all

local combat = parts.combat

local function whole(value)
	return math.floor(math.abs(tonumber(value) or 0) + 0.5)
end

---------------------------------------------------------------- all creatures

function Creature:setHealth(health)
	native.set_health(self, whole(health))
	return true
end

function Creature:setMaxHealth(health)
	native.set_max_health(self, whole(health))
	return true
end

function Creature:addHealth(change, kind)
	if native.creature(self, "name") == nil then
		return false
	elseif change >= 0 then
		native.heal(self, whole(change))
	else
		native.hurt(self, kind or COMBAT_PHYSICALDAMAGE, whole(change))
	end
	return true
end

function Creature:getBaseSpeed()
	return native.creature(self, "own_speed")
end

function Creature:setSpeed(speed)
	native.add_speed(self, whole(speed) - (self:getSpeed() or 0))
	return true
end

function Creature:changeSpeed(change)
	native.add_speed(self, math.floor(change))
	return true
end

function Creature:getOutfit()
	return native.outfit(self)
end

function Creature:setOutfit(look)
	native.set_outfit(self, look)
	return true
end

function Creature:getTarget()
	return old(native.target_of(self))
end

function Creature:setTarget(target)
	native.set_target(self, target)
	return true
end

function Creature:getMaster()
	return old(native.master_of(self))
end

function Creature:setMaster(master)
	native.set_master(self, master)
	return true
end

function Creature:getSummons()
	return all(native.summons(self))
end

-- By the number of who hurt it.
function Creature:getDamageMap()
	local map, wounds = {}, native.wounds(self)
	local now = os.time() * 1000
	for index = 1, #wounds, 3 do
		local number = native.creature(wounds[index], "number")
		if number then
			map[number] = { total = wounds[index + 1], ticks = now - wounds[index + 2] }
		end
	end
	return map
end

function Creature:getSkull()
	return native.creature(self, "character") and native.creature(self, "skull") or SKULL_NONE
end

function Creature:getZoneType()
	local tile = self:getTile()
	for flag, zone in pairs({
		[TILESTATE_PROTECTIONZONE] = ZONE_PROTECTION, [TILESTATE_NOPVPZONE] = ZONE_NOPVP,
		[TILESTATE_PVPZONE] = ZONE_PVP, [TILESTATE_NOLOGOUT] = ZONE_NOLOGOUT,
	}) do
		if tile and tile:hasFlag(flag) then
			return zone
		end
	end
	return ZONE_NORMAL
end

function Creature:addCondition(condition)
	-- The waits of spells are no conditions here.
	if condition.kind == CONDITION_SPELLCOOLDOWN then
		native.wait_spell(self, condition.variant, whole(condition.ticks))
		return true
	end
	return native.afflict(self, combat.affliction(condition))
end

function Creature:hasCondition(kind, variant)
	return native.condition(self, kind, nil, variant and variant ~= 0 and variant or nil) ~= nil
end

function Creature:getCondition(kind, slot, variant)
	return combat.condition_of(self, kind, slot or CONDITIONID_COMBAT, variant or 0)
end

function Creature:removeCondition(kind, slot, variant)
	return native.end_condition(self, kind, slot, variant)
end

local leaving = {} -- numbers of those being removed right now

function Creature:remove()
	local number = native.creature(self, "number")
	if number and not leaving[number] and native.monster_key(self) then
		leaving[number] = true
		parts.monsters.leave(self)
		leaving[number] = nil
	end
	if not native.remove_creature(self) then
		native.send_away(self)
	end
	return true
end

--------------------------------------------------------------------- players

function Player:getTown()
	return Town(native.creature(self, "town"))
end

function Player:setTown(town)
	return native.set_town(self, town:getId())
end

function Player:getSex()
	return native.creature(self, "is_male") and PLAYERSEX_MALE or PLAYERSEX_FEMALE
end

function Player:isPzLocked()
	return not native.may_leave(self)
end

function Player:hasSecureMode()
	return native.creature(self, "secure")
end

function Player:hasChaseMode()
	return native.creature(self, "chases")
end

function Player:addMana(change)
	if change >= 0 then
		native.give_mana(self, whole(change))
	else
		native.hurt(self, COMBAT_MANADRAIN, whole(change))
	end
	return true
end

function Player:addSoul(change)
	native.add_soul(self, math.floor(change))
	return true
end

local soul_of_promoted = 200
function Player:getMaxSoul()
	return self:isPromoted() and soul_of_promoted or 100
end

function Player:addExperience(amount)
	native.add_experience(self, whole(amount))
	return true
end

function Player:removeExperience(amount)
	native.take_experience(self, whole(amount))
	return true
end

function Player:getEffectiveSkillLevel(skill)
	local known = native.skill(self, skill)
	return known and known[2]
end

function Player:getSkillLevel(skill)
	local known = native.skill(self, skill)
	return known and known[1]
end

function Player:getSkillTries(skill)
	local known = native.skill(self, skill)
	return known and known[3]
end

function Player:addSkillTries(skill, tries)
	if skill == SKILL_MAGLEVEL then
		native.study(self, whole(tries))
	else
		native.train(self, skill, whole(tries))
	end
	return true
end

function Player:getMagicLevel()
	local known = native.magic(self)
	return known and known[2]
end

function Player:getBaseMagicLevel()
	local known = native.magic(self)
	return known and known[1]
end

function Player:getManaSpent()
	local known = native.magic(self)
	return known and known[3]
end

function Player:addManaSpent(amount)
	native.study(self, whole(amount))
	return true
end

function Player:setMagicLevel(level, spent)
	native.set_skill(self, 7, whole(level), whole(spent))
	return true
end

function Player:setSkillLevel(skill, level, tries)
	native.set_skill(self, skill, whole(level), whole(tries))
	return true
end

function Player:setMaxMana(most)
	native.set_max_mana(self, whole(most))
	return true
end

function Player:setCapacity(most)
	native.set_capacity(self, whole(most))
	return true
end

-- What is trained while away.
local TRAINS = "offline_training_skill"

function Player:getOfflineTrainingSkill()
	return native.data(self, TRAINS) or SKILL_NONE
end

function Player:setOfflineTrainingSkill(skill)
	return native.set_data(self, TRAINS, skill ~= SKILL_NONE and skill or nil)
end

function Player:getOfflineTrainingTime()
	return (native.training_time(self) or 0) * 60000
end

function Player:addOfflineTrainingTime(time)
	native.change_training_time(self, math.floor(time / 60000))
	return true
end

function Player:removeOfflineTrainingTime(time)
	native.change_training_time(self, -math.floor(time / 60000))
	return true
end

function Player:addOfflineTrainingTries(skill, tries, most)
	skill = skill == SKILL_MAGLEVEL and 7 or skill
	return native.train_away(self, skill, whole(tries), most or 0xFFFF)
end

local asked = {} -- where the dialog was shown, by number of the player
function Player:sendMultiOfflineTrainingDialog(position)
	asked[native.creature(self, "number")] = position
	return native.send(self, string.char(0x1B))
end

-- By the order the client lists them.
local picked = { SKILL_SWORD, SKILL_AXE, SKILL_CLUB, SKILL_DISTANCE, SKILL_MAGLEVEL, SKILL_FIST }
function parts.train_away(player, choice)
	local number = native.creature(player, "number")
	local trainer = asked[number]
	asked[number] = nil
	if picked[choice] and trainer and player:getPosition():getDistance(trainer) <= 1 and not player:isPzLocked() then
		player:setOfflineTrainingSkill(picked[choice])
		native.send_away(player)
	end
end

function Player:openMarket()
	return native.enter_market(self)
end

function Player:getIdleTime()
	return native.idle_time(self)
end

function Player:setTraining(trains)
	native.set_training(self, trains == true)
	return true
end

function Player:isTraining()
	return native.is_training(self)
end

-- It will be saved in a moment.
function Player:save()
	native.ask_save(self)
	return true
end

-- The client is told what changed as soon as it does.
function Player:reloadData()
	return true
end

function Player:getClient()
	-- Scripts take the last one for "has the windows of 15.40", which all have.
	return { version = 1540, os = CLIENTOS_NEW_WINDOWS, otcr = true }
end

function Player:isVip()
	return native.creature(self, "premium_until") > os.time()
end

Player.getVipDays = Player.getPremiumDays

function Player:getVipTime()
	return native.creature(self, "premium_until")
end

function Player:setStamina(minutes)
	native.set_stamina(self, whole(minutes))
	return true
end

function Player:setVocation(value)
	local vocation = type(value) == "table" and value or Vocation(value)
	if not vocation then
		return false
	end
	native.set_vocation(self, vocation:getId())
	return true
end

function Player:isPromoted()
	return self:getVocation():getPromotion() == nil and native.creature(self, "vocation") ~= 0
end

function Player:hasLearnedSpell(name)
	local spell = parts.spell_number(name)
	local taught = spell and native.taught_by_wheel(self, spell)
	if taught ~= nil then
		return taught
	end
	return native.data(self, "spell." .. name:lower()) ~= nil
end

function Player:learnSpell(name)
	local done = native.set_data(self, "spell." .. name:lower(), 1)
	native.tell_spells(self)
	return done
end

function Player:forgetSpell(name)
	return native.set_data(self, "spell." .. name:lower(), nil)
end

function Player:canLearnSpell(name)
	local spell = Spell(name)
	return spell ~= nil and spell:suits(self)
end

------------------------------------------------------------------ vocations

local promotions = { 5, 6, 7, 8, [9] = 10 }

function Vocation:getPromotion()
	return promotions[self.id] and Vocation(promotions[self.id]) or nil
end

function Vocation:getDemotion()
	for id, into in pairs(promotions) do
		if into == self.id then
			return Vocation(id)
		end
	end
end

for name, place in pairs({
	getHealthGain = 1, getManaGain = 2, getHealthGainTicks = 4, getManaGainTicks = 5,
}) do
	Vocation[name] = function(self)
		return native.vocation_gains(self.id)[place]
	end
end

-- Hundredths of an ounce, as all weights here.
function Vocation:getCapacityGain()
	return native.vocation_gains(self.id)[3] * 100
end

function Vocation:getHealthGainAmount()
	return 1
end

function Vocation:getManaGainAmount()
	return 2
end

function Vocation:getBaseAttackSpeed()
	return 2000
end

function Vocation:getRequiredSkillTries(skill, level)
	return native.tries_for(self.id, skill, level)
end

function Vocation:getRequiredManaSpent(level)
	return native.mana_for(self.id, level)
end

function Vocation:getSoulGainTicks()
	return self:getMaxSoul() > 100 and 15000 or 120000
end

function Vocation:getMaxSoul()
	return self.id >= 5 and self.id ~= 9 and soul_of_promoted or 100
end

---------------------------------------------------------------------- towns

local towns
local town_meta
local Town
Town, town_meta = classes.make("Town", nil, function(value)
	if not towns then
		towns = {}
		for id, facts in pairs(native.towns()) do
			towns[id] = setmetatable({
				id = id, name = facts[1],
				temple = { x = tonumber(facts[2]), y = tonumber(facts[3]), z = tonumber(facts[4]) },
			}, town_meta)
		end
	end
	if type(value) == "string" then
		for _, town in pairs(towns) do
			if town.name:lower() == value:lower() then
				return town
			end
		end
		return nil
	end
	return towns[value]
end)
town_meta.has_objects = true

function Town:getId() return self.id end
function Town:getName() return self.name end
function Town:getTemplePosition() return Position(self.temple) end

function Game.getTowns()
	Town(0)
	local list = {}
	for _, town in pairs(towns) do
		list[#list + 1] = town
	end
	return list
end
