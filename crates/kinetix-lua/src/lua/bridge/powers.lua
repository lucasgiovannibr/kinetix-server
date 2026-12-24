-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Icons, immunity, monks and stances, with the names of Canary.
local kinetix, parts = ...
local native, classes, combat = kinetix.native, parts.classes, parts.combat

---------------------------------------------------------------- all creatures

function Creature:setIcon(key, category, icon, count)
	native.set_icon(self, key, category, icon, math.max(0, math.floor(count or 0)))
	return true
end

function Creature:removeIcon(key)
	native.remove_icon(self, tostring(key))
	return true
end

function Creature:getIcon(key)
	local icon = native.icon(self, tostring(key))
	return icon and { category = icon[1], icon = icon[2], count = icon[3] } or nil
end

function Creature:setMoveLocked(held)
	native.hold(self, held)
	return true
end

function Creature:isMoveLocked()
	return native.held(self)
end

function Creature:setDirectionLocked(fixed)
	native.fix_direction(self, fixed)
	return true
end

function Creature:isDirectionLocked()
	return native.direction_fixed(self)
end

function Creature:setHiddenHealth(hidden)
	-- Some scripts give the creature itself to say yes.
	native.hide_health(self, hidden ~= nil and hidden ~= false)
	return true
end

function Creature:isHealthHidden()
	return native.hides_health(self)
end

function Creature:getPathTo(other, near, far, _, sight)
	local x, y, z = classes.xyz(other)
	return native.way_of(self, x, y, z, near or 0, far or 1, sight ~= false) or false
end

function Creature:isDead()
	return (native.creature(self, "health") or 0) == 0
end

function Monster:immune(value)
	if value ~= nil then
		native.set_immune(self, value)
	end
	return native.immune(self)
end

function Monster:changeTargetDistance(distance, time)
	return native.keep_distance(self, distance or 1, time or 12000)
end

function Monster:setType(kind, heal)
	local known = MonsterType(kind)
	return known ~= nil and native.become_monster(self, known.key, heal or false)
end

function Position:getPathTo(other, near, far, _, sight)
	return native.way({ self.x, self.y, self.z }, { other.x, other.y, other.z }, near or 0, far or 1, sight ~= false) or false
end

---------------------------------------------------------------------- waits

local by_kind = parts.spells_of

function Player:clearSpellCooldowns(spenders, builders, time)
	local spells
	if spenders or builders then
		spells = {}
		for _, kind in ipairs({ spenders and MonkSpell_Spender, builders and MonkSpell_Builder }) do
			for _, number in ipairs(kind and by_kind(kind) or {}) do
				spells[#spells + 1] = number
			end
		end
	end
	native.shorten_waits(self, spells, time or 0)
	return true
end

---------------------------------------------------------------------- monks

function Player:calculateFlatDamageHealing()
	return native.flat_bonus(self:getLevel())
end

function Player:getHarmony()
	return native.harmony(self)[1]
end

function Player:fillHarmony()
	native.build_harmony(self, 5)
	return true
end

function Player:addHarmony(charges)
	native.build_harmony(self, charges)
	return true
end

function Player:removeHarmony()
	native.spend_harmony(self)
	return true
end

function Player:getHarmonyDamage(least, most)
	local bonus = native.harmony_bonus(self)
	return math.floor(least * bonus), math.floor(most * bonus)
end

function Player:getVirtue()
	return native.harmony(self)[2]
end

function Player:setVirtue(virtue)
	return native.set_virtue(self, virtue or 0)
end

function Player:isSerene()
	return native.harmony(self)[3] == 1
end

function Player:setSerene(serene, time)
	if serene then
		local condition = Condition(CONDITION_SERENE, CONDITIONID_DEFAULT)
		condition:setTicks(time or -1)
		self:addCondition(condition)
	else
		self:removeCondition(CONDITION_SERENE)
	end
	return true
end

-------------------------------------------------------------------- stances

-- What the active ones do to spells; the rest of their rules is in a script.
local stances = {} -- by the number of the player
local elements = {
	["Master of Flames"] = COMBAT_FIREDAMAGE, ["Master of Thunder"] = COMBAT_ENERGYDAMAGE,
	["Master of Decay"] = COMBAT_DEATHDAMAGE,
}
local others = { ["Elemental Synthesis"] = "synthesis", ["Divine Defiance"] = "defiance" }

local function stance_of(player)
	local number = player:getId()
	stances[number] = stances[number] or {}
	return stances[number]
end

kinetix.listen("logout", function(who)
	stances[native.creature(who, "number") or 0] = nil
	return true
end)

function Player:setStance(name, active)
	local mine = stance_of(self)
	if others[name] then
		mine[others[name]] = active or nil
	elseif elements[name] then
		if active then
			mine.element = elements[name]
		elseif mine.element == elements[name] then
			mine.element = nil
		end
		-- Another stance drops the conversion that was waiting.
		mine.armed = nil
		native.set_stance(self, mine.element)
	else
		return false
	end
	return true
end

-- The element a spell takes this time, when a stance changes it.
function parts.convert(player, kind)
	local mine = stances[player:getId()]
	if not mine or not (kind == COMBAT_FIREDAMAGE or kind == COMBAT_ENERGYDAMAGE or kind == COMBAT_DEATHDAMAGE) then
		return nil
	end
	if mine.armed and kind ~= mine.armed then
		local into = mine.armed
		mine.armed = nil
		return into
	elseif kind == mine.element then
		mine.armed = mine.element
	end
end

function parts.magic_for(player, kind)
	local level, mine = native.magic_for(player, kind), stances[player:getId()]
	if mine and mine.synthesis and (kind == COMBAT_ICEDAMAGE or kind == COMBAT_EARTHDAMAGE) then
		level = level + math.floor(player:getMagicLevel() * 10 / 100)
	elseif mine and mine.defiance and (kind == COMBAT_HOLYDAMAGE or kind == COMBAT_HEALING) then
		level = level + math.floor(player:getEffectiveSkillLevel(SKILL_DISTANCE) * 6 / 100)
	end
	if combat.runic then
		level = math.floor(level * combat.runic / 100)
	end
	return level
end

-- Sprites that some effects have in the colors of the sorcerer's elements.
local colors = {}
for _, row in ipairs({
	{ CONST_ME_HITBYFIRE, CONST_ME_HITBYFIRE, CONST_ME_FIRE_PURPLE, CONST_ME_FIRE_BLACK },
	{ CONST_ME_FIREATTACK, CONST_ME_FIREATTACK, CONST_ME_FIREATTACK_PURPLE, CONST_ME_FIREATTACK_BLACK },
	{ CONST_ME_FIREAREA, CONST_ME_FIREAREA, CONST_ME_FIREAREA_PURPLE, CONST_ME_FIREAREA_BLACK },
	{ CONST_ME_ENERGYAREA, CONST_ME_ENERGYAREA_ORANGE, CONST_ME_ENERGYAREA, CONST_ME_ENERGYAREA_BLACK },
	{ CONST_ME_ENERGYHIT, CONST_ME_YELLOWENERGY, CONST_ME_ENERGYHIT, CONST_ME_OUTBURST_WHITE },
	{ CONST_ME_BIGCLOUDS, CONST_ME_BIGCLOUDS_ORANGE, CONST_ME_BIGCLOUDS, CONST_ME_BIGCLOUDS_BLACK },
	{ CONST_ME_MORTAREA, CONST_ME_MORTAREA_ORANGE, CONST_ME_MORTAREA_PURPLE, CONST_ME_MORTAREA },
	{ CONST_ME_DEATH_ECHO, CONST_ME_DEATH_ECHO_ORANGE, CONST_ME_DEATH_ECHO_PURPLE, CONST_ME_DEATH_ECHO },
	{ CONST_ME_CHAIN_LIGHTNING_ENERGY, CONST_ME_ORANGE_ENERGY_SPARK, CONST_ME_CHAIN_LIGHTNING_ENERGY, CONST_ME_WHITE_ENERGY_SPARK },
}) do
	if row[1] then
		colors[row[1]] = { [COMBAT_FIREDAMAGE] = row[2], [COMBAT_ENERGYDAMAGE] = row[3], [COMBAT_DEATHDAMAGE] = row[4] }
	end
end

function parts.effect_in(effect, element)
	return colors[effect] and colors[effect][element] or effect
end

------------------------------------------------------- the Wheel of Destiny

-- The names scripts give to stages, by a spell that each of them teaches.
local taught = {
	["Divine Grenade"] = 258, ["Great Death Beam"] = 260, ["Beam Mastery"] = 260,
	["Executioner's Throw"] = 261, ["Twin Burst"] = 262, ["Avatar of Steel"] = 264,
	["Avatar of Light"] = 265, ["Avatar of Storm"] = 266, ["Avatar of Nature"] = 267,
	["Divine Empowerment"] = 268, ["Avatar of Balance"] = 283, ["Spiritual Outburst"] = 295,
}

local function facts_of(player, spell)
	return native.spell_wheel(player, spell) or { 0, 0, 0, 0, 0, 0 }
end

function Player:revelationStageWOD(name)
	return facts_of(self, taught[name] or error("the wheel has no stage called " .. tostring(name), 2))[2]
end

function Player:instantSkillWOD(name, value)
	if value ~= nil then
		error("scripts do not change the wheel", 2)
	end
	return self:revelationStageWOD(name) > 0
end

function Player:upgradeSpellsWOD(name, value)
	if value ~= nil then
		error("scripts do not change the wheel", 2)
	end
	if name == "Divine Grenade" then
		-- The engine already makes its later stages stronger, by what the
		-- official client tells. The script would do it once more.
		return WHEEL_GRADE_NONE
	elseif taught[name] then
		return self:revelationStageWOD(name)
	end
	local spell = parts.spell_number(name)
	return spell and facts_of(self, spell)[1] or 0
end

for name, place in pairs({
	getWheelSpellAdditionalTarget = 4, getWheelSpellAdditionalRange = 5, getWheelSpellAdditionalDuration = 6,
}) do
	Player[name] = function(self, spell)
		local number = parts.spell_number(spell)
		return number and facts_of(self, number)[place] or 0
	end
end

function Player:getWheelSpellAdditionalArea(spell)
	local number = parts.spell_number(spell)
	return number ~= nil and facts_of(self, number)[3] > 0
end

-- Until when a player is an avatar, in milliseconds of the unix time.
function Player:avatarTimer(value)
	if value then
		native.become_avatar(self, math.max(0, math.floor(value - os.time() * 1000)))
		return true
	end
	local left = native.avatar_left(self)
	return left > 0 and os.time() * 1000 + left or 0
end

-- What it would load again is never out of date here.
function Player:reloadData()
	return true
end

-- Scripts call it only after putting the field of Divine Empowerment.
function Player:onThinkWheelOfDestiny()
	native.call_field(self)
	return true
end

function Player:wheelUnlockScroll(name)
	return native.read_scroll(self, type(name) == "string" and name or "")
end

-- Nothing or zero for the weapon held. False if it teaches nothing more, so
-- that what gives experience is not spent for nothing.
function Player:addWeaponExperience(experience, weapon)
	local amount = math.floor(tonumber(experience) or 0)
	return amount > 0 and native.study_weapon(self, math.min(amount, 0xFFFFFFFF), weapon or 0) or false
end

-- Monks that saw the eleven shrines get more points.
native.set_shrines("storage.49102", 11)

-- The aim that came with the words: nothing until the client sends one.
function Player:getSpellAim()
	local aim = kinetix.aim
	if aim and aim.player == self:getId() then
		return aim.option, aim.x and Position(aim.x, aim.y, aim.z) or nil
	end
	return 0, nil
end
