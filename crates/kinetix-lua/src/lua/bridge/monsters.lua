-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Monsters and their kinds, with the names of Canary. The engine keeps what a
-- kind is; here stays only what scripts ask and the engine has no use for.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old = classes.old

local kinds = {} -- by name
local by_race = {} -- by number in the bestiary
local names = {} -- as they were written

local monsters = { kinds = kinds }

---------------------------------------------------------------------- kinds

local type_meta
local MonsterType
MonsterType, type_meta = classes.make("MonsterType", nil, function(value)
	if type(value) == "number" then
		return by_race[value]
	end
	return type(value) == "string" and kinds[value:lower()] or nil
end)
type_meta.has_objects = true

function type_meta.__eq(one, other)
	return rawequal(one, other)
end

-- Two kinds may have the same name: the other one is a variant, known by both,
-- as in "Final|Mimar Haffar".
function Game.createMonsterType(name, variant)
	return setmetatable({ key = variant and variant ~= "" and variant .. "|" .. name or name }, type_meta)
end

function Game.getMonsterTypes()
	local list = {}
	for _, kind in pairs(kinds) do
		if not kind.key:find("|", 1, true) then
			list[kind:getName()] = kind
		end
	end
	return list
end

-- Those of a group of the bestiary.
function Game.getMonstersByRace(race)
	local list = {}
	for _, name in ipairs(names) do
		local kind = kinds[name:lower()]
		if kind:Bestiaryrace() == race and not name:find("|", 1, true) then
			list[#list + 1] = kind
		end
	end
	return list
end

function Game.getMonsterTypeByName(name)
	return MonsterType(name)
end

for name, fact in pairs({
	getName = "name", name = "name", getTypeName = "name", nameDescription = "description",
	getNameDescription = "description", maxHealth = "health", health = "health", experience = "experience",
	baseSpeed = "speed", corpseId = "corpse", getCorpseId = "corpse", manaCost = "mana", armor = "armor",
	defense = "defense", targetDistance = "distance", isSummonable = "summonable", isHostile = "hostile",
	isConvinceable = "convinceable", isIllusionable = "illusionable", isAttackable = "attackable",
	isPushable = "pushable", isBlockable = "shy", isForgeCreature = "forgeable",
}) do
	MonsterType[name] = function(self, value)
		if value ~= nil then
			error("MonsterType." .. name .. " to change a kind does not exist in Kinetix yet", 2)
		end
		return native.monster_kind(self.key, fact)
	end
end

for name, field in pairs({
	raceId = "race_id", bossRaceId = "boss_race",
	Bestiaryclass = "bestiary_class", Bestiaryrace = "bestiary_race", BestiarytoKill = "to_kill",
	BestiaryFirstUnlock = "first_unlock", BestiarySecondUnlock = "second_unlock",
	BestiaryCharmsPoints = "charm_points", BestiaryStars = "stars",
	BestiaryOccurrence = "occurrence", BestiaryLocations = "locations",
}) do
	MonsterType[name] = function(self)
		-- Some of these are also names of functions of the class.
		local value = rawget(self, field)
		if value == nil and field ~= "boss_class" then
			value = field == "locations" and "" or 0
		end
		return value
	end
end

-- How rare a boss is, by name; nothing for who is no boss.
function MonsterType:bossRace()
	local class = rawget(self, "boss_class")
	return class and ({ [RARITY_BANE] = "Bane", [RARITY_ARCHFOE] = "Archfoe", [RARITY_NEMESIS] = "Nemesis" })[class]
end

-- What it bleeds.
function MonsterType:race()
	return _G["RACE_" .. tostring(rawget(self, "blood") or "none"):upper()] or RACE_NONE
end

function MonsterType:getLoot()
	local list = native.monster_loot(self.key)
	for index, it in ipairs(list) do
		list[index] = {
			itemId = it[1], chance = it[2], minCount = it[3], maxCount = it[4],
			actionId = it[5] > 0 and it[5] or -1, subType = -1, text = "", childLoot = {},
		}
	end
	return list
end

-- Level and color.
function MonsterType:light(color, level)
	if color then
		return native.set_kind_light(self.key, level or 0, color)
	end
	return native.monster_kind(self.key, "light"), native.monster_kind(self.key, "light_color")
end

function MonsterType:isRewardBoss()
	return self.reward_boss == true
end

function MonsterType:familiar()
	return self.is_familiar == true
end

function MonsterType:getSummonList()
	return self.summons or {}
end

function MonsterType:getCreatureEvents()
	return self.events or {}
end

function MonsterType:registerEvent(name)
	self.events = self.events or {}
	table.insert(self.events, name)
	return true
end

-- Of those who come and go near a monster, scripts only care about itself.
local calls = {
	onThink = "think", onSpawn = "born", onAppear = "born", onSay = "hears",
	onPlayerAttack = "attacked", onDisappear = false,
}

local function assign(self, key, value)
	if calls[key] ~= nil then
		self.calls = self.calls or {}
		self.calls[key] = { run = value, number = kinetix.keep(value) }
	elseif key == "onMove" then
		parts.ignore("monster " .. key)
	else
		rawset(self, key, value)
	end
end

local function register(self, mask)
	local key = self.key:lower()
	for _, note in ipairs(native.define_monster(self.key, mask)) do
		native.log("debug", self.key .. ": " .. note)
	end
	local flags, boss, beasts = mask.flags or {}, mask.bosstiary, mask.Bestiary
	self.race_id = mask.raceId or boss and boss.bossRaceId
	self.blood = mask.race
	self.reward_boss = flags.rewardBoss or nil
	self.is_familiar = flags.familiar or nil
	if mask.events and #mask.events > 0 then
		self.events = mask.events
	end
	if boss then
		self.boss_race, self.boss_class = boss.bossRaceId, boss.bossRace
	end
	if beasts then
		self.bestiary_class, self.bestiary_race, self.to_kill = beasts.class, beasts.race, beasts.toKill
		self.first_unlock, self.second_unlock = beasts.FirstUnlock, beasts.SecondUnlock
		self.charm_points, self.stars = beasts.CharmsPoints, beasts.Stars
		self.occurrence, self.locations = beasts.Occurrence, beasts.Locations
	end
	if mask.summon and mask.summon.summons then
		self.summons = {}
		for index, summon in ipairs(mask.summon.summons) do
			self.summons[index] = { name = summon.name, chance = summon.chance, speed = summon.interval, max = summon.count }
		end
	end
	if not kinds[key] then
		names[#names + 1] = self.key
	end
	kinds[key] = self
	if rawget(self, "race_id") then
		by_race[self.race_id] = self
	end
	return true
end

local function create_loot(self, loot)
	for _, note in ipairs(native.add_loot(self.key, loot)) do
		native.log("warn", self.key .. ": " .. note)
	end
end

-- The library of Canary has its own; this one is put in its place.
function monsters.take_over()
	type_meta.__newindex = assign
	MonsterType.register = register
	MonsterType.createLoot = create_loot
	classes.own(register)
	classes.own(create_loot)
end

-- Kind of a monster that is in the world.
function monsters.kind_of(monster)
	local name = native.monster_key(monster)
	return name and kinds[name]
end

-- What each kind wants to hear, once it is known which scripts can run.
function monsters.finish()
	for name, kind in pairs(kinds) do
		for call, what in pairs(calls) do
			local known = what and kind.calls and kind.calls[call]
			if known and kinetix.can_run(known.number) then
				native.heed_kind(name, what)
			end
		end
		for _, event in ipairs(kind.events or {}) do
			local known = parts.creature_events[event:lower()]
			local what = known and parts.heeded[known.kind]
			if what and kinetix.can_run(known.number) then
				native.heed_kind(name, what)
			end
		end
	end
end

local function answer(who, name, ...)
	local kind = monsters.kind_of(who)
	local call = kind and kind.calls and kind.calls[name]
	if call and kinetix.can_run(call.number) then
		call.run(old(who), ...)
	end
end

function kinetix.hooks.born(who)
	answer(who, "onAppear", old(who))
	-- It may have been taken away right there.
	if native.monster_key(who) then
		answer(who, "onSpawn", old(who):getPosition())
	end
end

function kinetix.hooks.attacked(who, by)
	answer(who, "onPlayerAttack", old(by))
end

function monsters.think(who, interval)
	answer(who, "onThink", interval)
end

function monsters.hear(who, by, text)
	answer(who, "onSay", old(by), TALKTYPE_SAY, text)
end

-- An error there must not keep it in the world.
function monsters.leave(who)
	local ok, reason = pcall(answer, who, "onDisappear", old(who))
	if not ok then
		native.log("error", "script error in onDisappear: " .. tostring(reason))
	end
end

------------------------------------------------------------------- monsters

function Monster:isMonster()
	return true
end

function Monster:getType()
	return monsters.kind_of(self)
end

function Creature:getTypeName()
	return native.monster_key(self) and monsters.kind_of(self):getName() or self:getName()
end

function Monster:isChallenged()
	return native.is_challenged(self)
end

function Monster:addDefense(amount)
	native.add_defense(self, math.floor(amount))
	return true
end

function Monster:getDefense()
	return native.defense(self)
end

function Monster:addReflectElement(kind, percent)
	return native.add_reflection(self, kind, math.max(-100, math.min(100, math.floor(percent))))
end

-- Where it is now becomes where it is born.
function Monster:setSpawnPosition()
	return native.settle_here(self)
end

function Monster:selectTarget(target)
	native.set_target(self, target)
	return true
end

function Monster:getTargetList()
	local list = {}
	for _, other in ipairs(Game.getSpectators(self:getPosition(), false)) do
		if native.may_harm(self, other) then
			list[#list + 1] = other
		end
	end
	return list
end

function Monster:searchTarget()
	local here, best, best_far = self:getPosition(), nil, nil
	for _, other in ipairs(Game.getSpectators(here, false)) do
		local far = here:getDistance(other:getPosition())
		if other:isPlayer() and (not best or far < best_far) and native.may_harm(self, other) then
			best, best_far = other, far
		end
	end
	if best then
		native.set_target(self, best)
	end
	return best ~= nil
end

function Monster:isTarget(other)
	return other ~= nil and native.may_harm(self, other)
end

function Monster:getSpawnPosition()
	local x, y, z = native.monster_home(self)
	return x and Position(x, y, z) or self:getPosition()
end

-- `wide` and `force` both allow another tile near when that one is taken.
function Game.createMonster(name, position, wide, force, master)
	local x, y, z = classes.xyz(position)
	if not native.tile_exists(x, y, z) then
		return nil
	end
	return old(native.create_monster(tostring(name), x, y, z, master, wide or force or false))
end

function Player:getBestiaryKillCount(race)
	return native.hunted(self, race)
end

-- Whether everything about it is known.
function Player:isMonsterBestiaryUnlocked(race)
	return native.beast_stage(self, race) == 4
end

function Player:addBestiaryKill(name, amount)
	return native.count_kills(self, name, amount or 1)
end

function Player:addCharmPoints(points)
	native.add_charm_points(self, points, 0)
	return true
end

function Player:addMinorCharmEchoes(echoes)
	native.add_charm_points(self, 0, echoes)
	return true
end

function Player:charmExpansion(on)
	if on then
		native.expand_charms(self)
		return true
	end
	return native.has_charm_expansion(self)
end

-- In a hundred.
function Player:getCharmChance(charm)
	return native.charm_of(self, charm)[2] / 100
end

function Player:getCharmMonsterType(charm)
	return by_race[native.charm_of(self, charm)[1]]
end

function MonsterType:getMonstersByBestiaryStars(stars)
	return Game.getMonstersByBestiaryStars(stars)
end

function Game.getMonstersByBestiaryStars(stars)
	local list = {}
	for _, kind in pairs(kinds) do
		if kind.bestiary_class and kind.stars == stars then
			list[#list + 1] = kind
		end
	end
	table.sort(list, function(one, other)
		return one.key < other.key
	end)
	return list
end

local function name_of(race)
	local kind = by_race[race]
	return kind and kind:getName() or ""
end

function Game.getBoostedCreature()
	return name_of(native.boosted()[1])
end

function Game.getBoostedBoss()
	return name_of(native.boosted()[2])
end

-- From 0 to 3.
function Player:getBosstiaryLevel(name)
	local kind = MonsterType(name)
	return kind and kind.boss_race and native.boss_stage(self, kind.boss_race) or nil
end

function Player:getBosstiaryKills(name)
	local kind = MonsterType(name)
	return kind and kind.boss_race and native.hunted(self, kind.boss_race) or nil
end

function Player:addBosstiaryKill(name, amount)
	return native.count_kills(self, name, amount or 1)
end

function Player:getSlotBossId(place)
	local found = native.boss_place(self, place)
	return found and found[1] or 0
end

function Player:getBossBonus(place)
	local found = native.boss_place(self, place)
	return found and found[2] or 0
end

function Player:getPreyExperiencePercentage(race)
	return 100 + native.prey_bonus(self, race, 2)
end

function Player:getPreyLootPercentage(race)
	return native.prey_bonus(self, race, 3)
end

function Player:isMonsterPrey(race)
	for kind = 0, 3 do
		if native.prey_bonus(self, race, kind) > 0 then
			return true
		end
	end
	return false
end

function Player:getPreyCards()
	return native.prey_cards(self)
end

function Player:addPreyCards(amount)
	native.add_prey_cards(self, amount)
	return true
end

-- Opens the next closed prey, or tells whether all are open. Without premium time
-- the second is bought before the third.
function Player:preyThirdSlot(open)
	if open then
		native.buy_prey(self)
		return true
	end
	return native.all_preys_open(self)
end

-- Every boss whose fight a player still has to wait for.
function Player:sendBosstiaryCooldownTimer()
	local waits, message = self:kv():scoped("boss.cooldown"), NetworkMessage()
	local list = {}
	for _, kind in pairs(kinds) do
		local ends = kind.boss_race and waits:get(tostring(kind.boss_race))
		if ends then
			list[#list + 1] = { kind.boss_race, math.max(0, tonumber(ends) or 0) }
		end
	end
	table.sort(list, function(one, other)
		return one[1] < other[1]
	end)
	message:addByte(0xBD)
	message:addU16(#list)
	for _, it in ipairs(list) do
		message:addU32(it[1])
		message:addU64(it[2])
	end
	return message:sendToPlayer(self)
end

-- Nothing comes if it does not exist or while not all of it has come yet.
function Game.startRaid(name)
	return native.start_raid(tostring(name)) or RETURNVALUE_NOERROR
end

function Game.getRaids()
	local list = native.raids()
	for index, facts in ipairs(list) do
		local name, seconds = facts[1], tonumber(facts[3])
		local spawns = native.raid_monsters(name)
		for number, spawn in ipairs(spawns) do
			spawns[number] = {
				name = spawn[1],
				position = Position(tonumber(spawn[2]), tonumber(spawn[3]), tonumber(spawn[4])),
			}
		end
		list[index] = {
			name = name, running = facts[2] == "true",
			startsIn = seconds, spawns = spawns, announced = facts[4] == "true",
		}
	end
	return list
end

function Game.getMonsterCount()
	return native.monster_count()
end

return monsters
