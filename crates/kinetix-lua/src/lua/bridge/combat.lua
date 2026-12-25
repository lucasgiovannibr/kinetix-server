-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Blows and conditions, as Canary's scripts describe them. Each is turned once
-- into something of the engine; casting only gives it the amounts.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old = classes.old

local combat = {} -- what the other parts use from here
parts.combat = combat

local function made(name, create)
	local methods, meta = classes.make(name, nil, create)
	meta.has_objects = true
	return methods, meta
end

-- Several scripts name parameters that never existed; Canary leaves them out
-- without a word.
local function unknown_parameter(what)
	native.log("debug", (kinetix.file() or "?") .. ": the " .. what .. " has no such parameter")
	return false
end

----------------------------------------------------------------------- areas

-- In the drawings 1 is hit, 2 is the center and 3 is both.
local function tiles(drawing)
	local center_x, center_y
	for y, row in ipairs(drawing) do
		for x, mark in ipairs(row) do
			if mark == 2 or mark == 3 then
				center_x, center_y = x, y
			end
		end
	end
	if not center_x then
		error("the area has no center", 3)
	end
	local list = {}
	for y, row in ipairs(drawing) do
		for x, mark in ipairs(row) do
			if mark == 1 or mark == 3 then
				list[#list + 1] = x - center_x
				list[#list + 1] = y - center_y
			end
		end
	end
	return list
end

function createCombatArea(drawing, diagonal)
	if type(drawing) ~= "table" then
		error("an area is expected", 2)
	end
	return native.area(tiles(drawing), diagonal and tiles(diagonal) or nil)
end

------------------------------------------------------------------ conditions

local Condition, condition_meta
Condition, condition_meta = made("Condition", function(kind, slot, variant)
	if type(kind) ~= "number" then
		error("the condition has no type", 2)
	end
	return setmetatable({ kind = kind, slot = slot or CONDITIONID_COMBAT, variant = variant or 0, given = {} }, condition_meta)
end)

local P = {}
for name, value in pairs(parts.constants) do
	local key = name:match("^CONDITION_PARAM_(.+)$")
	if key then
		P[key] = value
	end
end

-- What a condition can change about someone: parameter, then the names here.
local strengths = {
	[P.SKILL_MELEE] = { "skill1", "skill2", "skill3" },
	[P.SKILL_MELEEPERCENT] = { "skill1_percent", "skill2_percent", "skill3_percent" },
	[P.STAT_MAGICPOINTS] = { "magic" }, [P.STAT_MAGICPOINTSPERCENT] = { "magic_percent" },
	[P.STAT_MAXHITPOINTS] = { "max_health" }, [P.STAT_MAXHITPOINTSPERCENT] = { "max_health_percent" },
	[P.STAT_MAXMANAPOINTS] = { "max_mana" }, [P.STAT_MAXMANAPOINTSPERCENT] = { "max_mana_percent" },
	[P.SKILL_CRITICAL_HIT_CHANCE] = { "critical_chance" }, [P.SKILL_CRITICAL_HIT_DAMAGE] = { "critical_damage" },
	[P.SKILL_LIFE_LEECH_AMOUNT] = { "life_leech" }, [P.SKILL_MANA_LEECH_AMOUNT] = { "mana_leech" },
	[P.BUFF_DAMAGEDEALT] = { "dealt_percent" }, [P.BUFF_DAMAGERECEIVED] = { "received_percent" },
	[P.BUFF_HEALINGDEALT] = { "heals_percent" }, [P.BUFF_HEALINGRECEIVED] = { "healed_percent" },
}
for skill, name in ipairs({ "FIST", "CLUB", "SWORD", "AXE", "DISTANCE", "SHIELD", "FISHING" }) do
	strengths[P["SKILL_" .. name]] = { "skill" .. skill - 1 }
	strengths[P["SKILL_" .. name .. "PERCENT"]] = { "skill" .. skill - 1 .. "_percent" }
end

strengths[P.CHARM_CHANCE_MODIFIER] = { "charm_chance" }

local protections, increases = {}, {}
for name, element in pairs({
	PHYSICAL = COMBAT_PHYSICALDAMAGE, FIRE = COMBAT_FIREDAMAGE, ENERGY = COMBAT_ENERGYDAMAGE,
	ICE = COMBAT_ICEDAMAGE, EARTH = COMBAT_EARTHDAMAGE, DEATH = COMBAT_DEATHDAMAGE,
	HOLY = COMBAT_HOLYDAMAGE, LIFEDRAIN = COMBAT_LIFEDRAIN, MANADRAIN = COMBAT_MANADRAIN,
	DROWN = COMBAT_DROWNDAMAGE,
}) do
	protections[P["ABSORB_" .. name .. "PERCENT"]] = element
	increases[P["INCREASE_" .. name .. "PERCENT"]] = element
end

function Condition:setParameter(key, value)
	if key == nil then
		return unknown_parameter("condition")
	end
	if type(value) == "boolean" then
		value = value and 1 or 0
	end
	if key == P.TICKS then
		self.ticks = value
	elseif key == P.SUBID then
		self.variant = value
	elseif key == P.SPEED then
		self.speed = { 1, 40 + value, 1, 40 + value }
		self.kind = value > 0 and CONDITION_HASTE or CONDITION_PARALYZE
	else
		self.given[key] = value
	end
	self.ready = nil
	return true
end

function Condition:setFormula(least_times, least_plus, most_times, most_plus)
	self.speed = { least_times, least_plus, most_times, most_plus }
	self.ready = nil
	return true
end

function Condition:setTicks(ticks)
	self.ticks = ticks
	self.ready = nil
	return true
end

local parts_of_look = {
	"lookTypeEx", "lookType", "lookHead", "lookBody", "lookLegs", "lookFeet", "lookAddons", "lookMount",
	"lookMountHead", "lookMountBody", "lookMountLegs", "lookMountFeet",
}

function Condition:setOutfit(look, ...)
	if type(look) ~= "table" then
		local values = { look, ... }
		look = {}
		for index, name in ipairs(parts_of_look) do
			look[name] = values[index]
		end
	end
	self.look = look
	self.ready = nil
	return true
end

-- Most times one condition hurts; those without an end stop there.
local MOST_ROUNDS = 2000

function Condition:addDamage(rounds, time, value)
	self.rounds = self.rounds or {}
	self.every = math.max(time, 1000)
	local last = rounds == -1 and MOST_ROUNDS or math.min(rounds, MOST_ROUNDS)
	for _ = 1, last do
		self.rounds[#self.rounds + 1] = math.abs(math.floor(value))
	end
	self.ready = nil
	return true
end

function Condition:clone()
	local copy = setmetatable({}, condition_meta)
	for key, value in pairs(self) do
		copy[key] = value
	end
	copy.given, copy.rounds, copy.ready = {}, nil, nil
	for key, value in pairs(self.given) do
		copy.given[key] = value
	end
	if self.rounds then
		copy.rounds = { unpack(self.rounds) }
	end
	return copy
end

function Condition:getId() return self.slot end
function Condition:getSubId() return self.variant end
function Condition:getType() return self.kind end
function Condition:getTicks() return self.ticks or 0 end
function Condition:getEndTime() return os.time() * 1000 + (self.ticks or 0) end
function Condition:delete() end

local hurts = {
	[CONDITION_POISON] = true, [CONDITION_FIRE] = true, [CONDITION_ENERGY] = true,
	[CONDITION_BLEEDING] = true, [CONDITION_DROWN] = true, [CONDITION_FREEZING] = true,
	[CONDITION_DAZZLED] = true, [CONDITION_CURSED] = true, [CONDITION_AGONY] = true,
}

local function harm(self, given, told)
	told.lasts = nil
	told.delayed = (given[P.DELAYED] or 0) ~= 0
	told.every = self.every or given[P.TICKINTERVAL] or 2000
	if self.rounds then
		told.rounds = self.rounds
	elseif given[P.PERIODICDAMAGE] then
		local ticks = self.ticks and self.ticks > 0 and self.ticks or told.every * MOST_ROUNDS
		told.rounds = {}
		for index = 1, math.min(MOST_ROUNDS, math.max(1, math.floor(ticks / told.every))) do
			told.rounds[index] = math.abs(given[P.PERIODICDAMAGE])
		end
	else
		local least, most = math.abs(given[P.MINVALUE] or 0), math.abs(given[P.MAXVALUE] or 0)
		told.total = { math.min(least, most), math.max(least, most) }
		told.first = math.abs(given[P.STARTVALUE] or 0)
	end
end

local function strengthen(given, told)
	local strength, resistances, amplified = {}, {}, {}
	for key, value in pairs(given) do
		for _, name in ipairs(strengths[key] or {}) do
			strength[name] = value
		end
		if protections[key] then
			resistances[protections[key]] = value
		elseif increases[key] then
			amplified[increases[key]] = value
		end
	end
	strength.resistances, strength.amplified = resistances, amplified
	told.strength = strength
end

-- What the engine needs to know about a condition.
function combat.affliction(self)
	if self.ready then
		return self.ready
	end
	local given = self.given
	local told = {
		kind = self.kind, slot = self.slot, variant = self.variant,
		lasts = self.ticks and self.ticks > 0 and self.ticks or nil,
		buff = (given[P.BUFF_SPELL] or 0) ~= 0,
	}
	if hurts[self.kind] then
		harm(self, given, told)
	elseif self.speed then
		told.speed = self.speed
	elseif self.look then
		told.outfit = self.look
	elseif self.kind == CONDITION_LIGHT then
		told.light = { given[P.LIGHT_LEVEL] or 0, given[P.LIGHT_COLOR] or 215 }
	elseif self.kind == CONDITION_REGENERATION then
		told.regeneration = {
			math.floor(given[P.HEALTHGAIN] or 0), given[P.HEALTHTICKS] or 1000,
			math.floor(given[P.MANAGAIN] or 0), given[P.MANATICKS] or 1000,
		}
	elseif self.kind == CONDITION_MANASHIELD and given[P.MANASHIELD] then
		told.shield = math.max(0, math.floor(given[P.MANASHIELD]))
	elseif self.kind == CONDITION_ATTRIBUTES or self.kind == CONDITION_MENTOROTHER then
		strengthen(given, told)
	end
	self.ready = native.affliction(told)
	return self.ready
end

-- A condition someone has, as scripts see it.
function combat.condition_of(creature, kind, slot, variant)
	local known = native.condition(creature, kind, slot, variant)
	if known then
		local condition = Condition(kind, slot, known[1])
		condition.ticks = known[3] or -1
		return condition
	end
end

-------------------------------------------------------------------- variants

local variant_meta
local Variant
Variant, variant_meta = made("Variant", function(value)
	local variant = setmetatable({ type = 0 }, variant_meta)
	if type(value) == "number" then
		variant.number = value
		variant.type = 1
	elseif type(value) == "string" then
		variant.string = value
		variant.type = 4
	elseif type(value) == "table" then
		variant.pos = Position(value.x, value.y, value.z)
		variant.type = 2
	elseif value then
		variant.number = value:getId()
		variant.type = 1
	end
	return variant
end)

function Variant:getNumber() return self.number or 0 end
function Variant:getString() return self.string or "" end
function Variant:getPosition() return self.pos or Position() end

function positionToVariant(position) return Variant(position) end
function numberToVariant(number) return Variant(number) end
function stringToVariant(text) return Variant(text) end

----------------------------------------------------------------------- blows

local Combat, combat_meta
Combat, combat_meta = made("Combat", function()
	return setmetatable({ given = {}, conditions = {}, calls = {}, strikes = {} }, combat_meta)
end)

-- What a monster's spell was told to do, while it is being cast.
combat.amount = nil

function Combat:setParameter(key, value)
	if key == nil then
		return unknown_parameter("combat")
	end
	if type(value) == "boolean" then
		value = value and 1 or 0
	end
	if key == COMBAT_PARAM_DISPEL then
		self.cures = self.cures or {}
		table.insert(self.cures, value)
	else
		self.given[key] = value
	end
	self.strikes = {}
	return true
end

function Combat:setArea(area)
	self.area = area
	self.strikes = {}
	return true
end

function Combat:addCondition(condition)
	table.insert(self.conditions, condition)
	self.strikes = {}
	return true
end

-- The function is often a global that the next file will replace.
function Combat:setCallback(key, run)
	if type(run) == "string" then
		run = _G[run]
	end
	if type(run) ~= "function" then
		error("the combat needs a function here", 2)
	end
	self.calls[key] = run
	return true
end

function Combat:setFormula(kind, least_times, least_plus, most_times, most_plus)
	self.formula = { kind, least_times, least_plus, most_times, most_plus }
	return true
end

function Combat:setOrigin()
	return true
end

-- `into` is another element for this time, and `natural` tells a spell of its
-- own element.
local function strike_of(self, heals, into, natural)
	local ready = {}
	for index, condition in ipairs(self.conditions) do
		ready[index] = combat.affliction(condition)
	end
	local key = (heals and 1 or 0) + (natural and 2 or 0) + (into or 0) * 4
	local known = self.strikes[key]
	if known then
		-- A condition may have changed since.
		local same = true
		for index, affliction in ipairs(ready) do
			same = same and rawequal(known.afflictions[index], affliction)
		end
		if same then
			return known.strike
		end
	end
	local given = self.given
	local kind = into or given[COMBAT_PARAM_TYPE]
	local effect = given[COMBAT_PARAM_EFFECT]
	local function flag(key)
		return (given[key] or 0) ~= 0
	end
	local calls = self.calls
	known = { afflictions = ready }
	known.strike = native.strike({
		element = kind and kind ~= COMBAT_NONE and kind or 0,
		heals = heals,
		defended = flag(COMBAT_PARAM_BLOCKSHIELD),
		armored = flag(COMBAT_PARAM_BLOCKARMOR),
		natural = natural,
		effect = into and effect and parts.effect_in(effect, into) or effect,
		missile = given[COMBAT_PARAM_DISTANCEEFFECT],
		leaves = given[COMBAT_PARAM_CREATEITEM],
		only_top = flag(COMBAT_PARAM_TARGETCASTERORTOPMOST),
		aggressive = given[COMBAT_PARAM_AGGRESSIVE] ~= 0 and not heals,
		afflictions = ready,
		cures = self.cures,
		area = self.area,
		tells = calls[CALLBACK_PARAM_TARGETTILE] ~= nil or calls[CALLBACK_PARAM_TARGETCREATURE] ~= nil,
	})
	self.strikes[key] = known
	return known.strike
end

-- Least and most, negative to hurt, and what part is of an element.
local function amounts(self, creature)
	local kind = self.given[COMBAT_PARAM_TYPE]
	if not kind or kind == COMBAT_NONE then
		return nil
	end
	local formula, calls = self.formula, self.calls
	if formula and formula[1] == COMBAT_FORMULA_DAMAGE then
		return formula[2], formula[4]
	elseif not creature then
		return nil
	elseif not creature:isPlayer() then
		local amount = combat.amount
		if amount then
			return -amount[1], -amount[2]
		end
		return nil
	end
	if calls[CALLBACK_PARAM_LEVELMAGICVALUE] then
		return calls[CALLBACK_PARAM_LEVELMAGICVALUE](creature, creature:getLevel(), parts.magic_for(creature, kind))
	elseif calls[CALLBACK_PARAM_SKILLVALUE] then
		local skill, attack, element, extra = native.weapon_facts(creature)
		local least, most = calls[CALLBACK_PARAM_SKILLVALUE](creature, skill, attack, 1)
		return least, most, element, extra and attack > 0 and extra / attack
	elseif formula and formula[1] == COMBAT_FORMULA_LEVELMAGIC then
		local base = creature:getLevel() * 2 + creature:getMagicLevel() * 3
		return base * formula[2] + formula[3], base * formula[4] + formula[5]
	elseif formula and formula[1] == COMBAT_FORMULA_SKILL then
		return formula[3], -native.damage_of_weapon(creature) * formula[4] + formula[5]
	end
end

local function whole(value)
	return value and math.floor(math.abs(value) + 0.5)
end

local function hit(self, creature, target, x, y, z)
	local cast = combat.cast
	local least, most, element, share = amounts(self, creature)
	local kind = self.given[COMBAT_PARAM_TYPE]
	local heals = kind == COMBAT_HEALING or least ~= nil and least + most > 0
	local casting, into, natural = combat.casting, nil, false
	if casting and casting.player == creature then
		into, natural = casting.convert(kind, heals), true
		if into then
			natural = false
		elseif least and kind == COMBAT_FIREDAMAGE and casting.fiery then
			-- The part that comes from the level stays as it is.
			local level = creature:getLevel() / 5
			local stage = native.destruction(creature)
			local more = 0.04 + (stage > 0 and (stage + 1) / 100 or 0)
			least = least - math.max(0, math.abs(least) - level) * more
			most = most - math.max(0, math.abs(most) - level) * more
		end
		if casting.halves and least and not heals then
			least, most = least / 2, most / 2
		end
	end
	local strike = strike_of(self, heals, into, natural)
	local first_least, first_most = whole(least), whole(most)
	local extra_least, extra_most
	if share and element then
		extra_least, extra_most = whole(least * share), whole(most * share)
		first_least, first_most = first_least - extra_least, first_most - extra_most
	end
	return native.hit(creature, strike, target, x, y, z, first_least, first_most, extra_least and element, extra_least, extra_most,
		cast and cast.spell, cast and cast.rune)
end

------------------------------------------------------------ from one to another

local function near(one, other)
	return (one.x - other.x) ^ 2 + (one.y - other.y) ^ 2
end

-- Goes from target to target, always to the nearest that will do.
local function chain(self, creature, target)
	local many, reach, returns = self.calls[CALLBACK_PARAM_CHAINVALUE](creature)
	many, reach = many or 1, reach or 1
	local pick = self.calls[CALLBACK_PARAM_CHAINPICKER]
	local link = self.given[COMBAT_PARAM_CHAIN_EFFECT]
	local reached, path = {}, {}
	local here = (target or creature):getPosition()
	if target then
		reached[target:getId()] = true
		path[1] = target
	end
	local back = #path
	while #path < many do
		local best, best_far
		for _, other in ipairs(native.around(here.x, here.y, here.z, reach, reach, false)) do
			other = old(other)
			if other and other ~= creature and not reached[other:getId()] then
				local place = other:getPosition()
				local far = near(here, place)
				if (not best or far < best_far) and native.may_harm(creature, other)
					and (not pick or pick(creature, other))
					and native.clear_line(here.x, here.y, here.z, place.x, place.y, place.z) then
					best, best_far = other, far
				end
			end
		end
		if best then
			if link and link ~= 0 then
				parts.trace(here, best:getPosition(), link)
			end
			reached[best:getId()] = true
			path[#path + 1] = best
			here, back = best:getPosition(), #path
		elseif returns and back > 1 then
			back = back - 1
			here = path[back]:getPosition()
		else
			break
		end
	end
	for _, other in ipairs(path) do
		hit(self, creature, other)
	end
	return #path > 0
end

-- Shows an effect on each tile of the way between two positions.
function parts.trace(from, to, effect)
	local steps = math.max(math.abs(from.x - to.x), math.abs(from.y - to.y))
	for step = 1, steps do
		local x = math.floor(from.x + (to.x - from.x) * step / steps + 0.5)
		local y = math.floor(from.y + (to.y - from.y) * step / steps + 0.5)
		native.effect(x, y, from.z, effect)
	end
end

-- What is cast now, or was when what comes later was planned: the variant goes
-- with it, or says the name of the spell.
local function cast_of(variant)
	return variant.cast or combat.cast or parts.cast_named(variant.instantName)
end

function Combat:execute(creature, variant)
	local before = combat.cast
	combat.cast = type(variant) == "table" and cast_of(variant) or before
	local ok, done = pcall(self.carry_out, self, creature, variant)
	combat.cast = before
	if not ok then
		error(done, 0)
	end
	return done
end

function Combat:carry_out(creature, variant)
	creature = Creature(creature)
	if not creature or not variant then
		return false
	end
	local target, position = nil, variant.pos
	if variant.number then
		target = Creature(variant.number)
	elseif variant.string and not position then
		target = Player(variant.string)
	end
	if not target and not position then
		return false
	end
	if self.calls[CALLBACK_PARAM_CHAINVALUE] then
		return chain(self, creature, target)
	end
	if target and self.area then
		target, position = nil, target:getPosition()
	end
	local reached, creatures
	if target then
		reached, creatures = hit(self, creature, target)
	else
		reached, creatures = hit(self, creature, nil, position.x, position.y, position.z)
	end
	if (self.given[COMBAT_PARAM_USECHARGES] or 0) ~= 0 and creature:isPlayer() then
		native.wear_charge(creature)
	end
	local on_tile, on_creature = self.calls[CALLBACK_PARAM_TARGETTILE], self.calls[CALLBACK_PARAM_TARGETCREATURE]
	if on_tile then
		for _, tile in ipairs(reached or {}) do
			on_tile(creature, Position(tile.x, tile.y, tile.z))
		end
	end
	if on_creature then
		for _, other in ipairs(creatures or {}) do
			other = old(other)
			if other then
				on_creature(creature, other)
			end
		end
	end
	return true
end

----------------------------------------------------------------- without combat

local plain = {} -- strikes with nothing but damage, by what they do

local function simple(kind, heals, effect, origin)
	origin = origin or ORIGIN_SPELL
	local key = (kind * 16 + origin) * 0x20000 + (effect or 0) * 2 + (heals and 1 or 0)
	plain[key] = plain[key] or native.strike({
		element = kind, heals = heals, effect = effect, aggressive = not heals, origin = origin,
	})
	return plain[key]
end

local function attacker(value)
	return value and value ~= 0 and Creature(value) or nil
end

function doTargetCombatHealth(by, target, kind, least, most, effect, origin)
	target = Creature(target)
	if not target then
		return false
	end
	local heals = kind == COMBAT_HEALING or least + most > 0
	native.hit(attacker(by), simple(kind, heals, effect ~= CONST_ME_NONE and effect or nil, origin), target, nil, nil, nil, whole(least), whole(most), nil, nil, nil,
		combat.cast and combat.cast.spell, combat.cast and combat.cast.rune)
	return true
end
doTargetCombat = doTargetCombatHealth

function doTargetCombatMana(by, target, least, most, effect, origin)
	return doTargetCombatHealth(by, target, COMBAT_MANADRAIN, least, most, effect, origin)
end

function doAreaCombatHealth(by, kind, position, area, least, most, effect)
	local x, y, z = classes.xyz(position)
	local heals = kind == COMBAT_HEALING or least + most > 0
	local strike = native.strike({
		element = kind, heals = heals, effect = effect, aggressive = not heals,
		area = type(area) == "userdata" and area or nil,
	})
	native.hit(attacker(by), strike, nil, x, y, z, whole(least), whole(most), nil, nil, nil,
		combat.cast and combat.cast.spell, combat.cast and combat.cast.rune)
	return true
end

function doTargetCombatCondition(by, target, condition)
	target = Creature(target)
	return target and native.afflict(target, combat.affliction(condition), attacker(by)) or false
end

function doChallengeCreature(player, monster)
	player, monster = Creature(player), Creature(monster)
	if player and monster and monster:isMonster() then
		return native.challenge(monster, player)
	end
	return false
end

return combat
