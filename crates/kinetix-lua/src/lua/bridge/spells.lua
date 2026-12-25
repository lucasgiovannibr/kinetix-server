-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Spells and runes: who may cast them, what they cost and who they reach.
local kinetix, parts = ...
local native, classes, combat = kinetix.native, parts.classes, parts.combat
local old = classes.old

local words = {} -- spells players say, by their words
local names = {} -- those with words, by name
local runes = {} -- and runes, which may have the same names
local longest = 0

local Spell, spell_meta
Spell, spell_meta = classes.make("Spell", nil, function(kind)
	local known = type(kind) == "string" and (names[kind:lower()] or words[kind:lower()] or runes[kind:lower()])
	if known then
		return known
	elseif kind == "instant" or kind == "rune" or kind == SPELL_INSTANT or kind == SPELL_RUNE then
		return setmetatable({ rune = kind == "rune" or kind == SPELL_RUNE, facts = {} }, spell_meta)
	end
	for _, spell in pairs(names) do
		if type(kind) == "number" and spell.facts.id == kind then
			return spell
		end
	end
end)
spell_meta.has_objects = true

-- Each sets a value when given one and tells it otherwise.
for _, name in ipairs({
	"name", "id", "words", "level", "magicLevel", "mana", "manaPercent", "soul", "range", "cooldown", "charges",
	"runeId", "isAggressive", "isPremium", "isEnabled", "isSelfTarget", "isBlockingWalls", "blockWalls", "needTarget",
	"needWeapon", "needLearn", "needDirection", "needCasterTargetOrDirection", "hasParams", "hasPlayerNameParam",
	"allowOnSelf", "allowFarUse", "checkFloor", "setPzLocked", "monkSpellType",
}) do
	Spell[name] = function(self, value)
		if value == nil then
			return self.facts[name]
		end
		self.facts[name] = value
		return true
	end
end

for _, name in ipairs({ "castSound", "impactSound" }) do
	Spell[name] = function()
		return true
	end
end

local groups = {
	none = 0, attack = 1, healing = 2, support = 3, special = 4, conjure = 5, crippling = 6, focus = 7,
	ultimatestrikes = 8, greatbeams = 9, burstsofnature = 10, virtue = 11,
}

function Spell:group(first, second)
	if first == nil then
		return self.facts.group, self.facts.second_group
	end
	self.facts.group = groups[first] or tonumber(first)
	self.facts.second_group = second and (groups[second] or tonumber(second))
	return true
end

function Spell:groupCooldown(first, second)
	if first == nil then
		return self.facts.group_cooldown, self.facts.second_cooldown
	end
	self.facts.group_cooldown, self.facts.second_cooldown = first, second
	return true
end

function Spell:isBlocking(solid, creature)
	self.facts.solid, self.facts.creature = solid, creature
	return true
end

function Spell:vocation(...)
	local list = { ... }
	if #list == 0 then
		return self.facts.vocations
	end
	local vocations = self.facts.vocations or {}
	for _, text in ipairs(list) do
		vocations[text:match("^[^;]+"):lower()] = true
	end
	self.facts.vocations = vocations
	return true
end

function Spell:onCastSpell(run)
	self.run = run
end

-- Scripts also set it as a field.
function spell_meta.__newindex(self, key, value)
	rawset(self, key == "onCastSpell" and "run" or key, value)
end

local function rules_of(spell)
	local facts = spell.facts
	return native.spell_rules({
		number = facts.id, level = facts.level, magic_level = facts.magicLevel, mana = facts.mana,
		mana_percent = facts.manaPercent, soul = facts.soul, cooldown = facts.cooldown,
		group = facts.group, group_cooldown = facts.group_cooldown,
		second_group = facts.second_group, second_cooldown = facts.second_cooldown,
		premium = facts.isPremium, aggressive = facts.isAggressive ~= false,
		needs_weapon = facts.needWeapon, needs_target = facts.needTarget,
		range = facts.range and math.max(facts.range, 0) or 0,
		needs_free_tile = facts.creature, needs_open_tile = facts.solid,
	})
end

local function fizzle(player, text)
	native.tell(player, "failure", text)
	player:getPosition():sendMagicEffect(CONST_ME_POFF)
	return false
end

local function suits(player, spell)
	local vocations = spell.facts.vocations
	if not vocations or player:getGroup():getAccess() then
		return true
	end
	return vocations[player:getVocation():getName():lower()] or false
end

function Spell:suits(player)
	return suits(player, self)
end

local function ahead(creature)
	local position = creature:getPosition()
	position:getNextPosition(creature:getDirection())
	return Variant(position)
end

-- Numbers of the spells of monks that gather harmony, or spend it.
function parts.spells_of(kind)
	local list = {}
	for _, spell in pairs(names) do
		if spell.facts.monkSpellType == kind and spell.facts.id then
			list[#list + 1] = spell.facts.id
		end
	end
	return list
end

-- What the vocation and the stance of the player change in this cast.
local function casting(player)
	local vocation = native.creature(player, "vocation")
	local monk = vocation == 9 or vocation == 10
	local bond = monk and native.bond(player)
	local decided, into = false, nil
	return {
		player = player,
		-- Without the bond of a fist weapon their spells do half.
		halves = monk and not bond,
		fiery = native.stance(player) == COMBAT_FIREDAMAGE,
		convert = function(kind, heals)
			if heals or not kind or kind == COMBAT_NONE then
				return nil
			elseif monk then
				local own = bond or COMBAT_PHYSICALDAMAGE
				return own ~= kind and own or nil
			end
			-- All the hits of a cast are alike.
			if not decided then
				decided, into = true, parts.convert(player, kind)
			end
			return into
		end,
	}
end

-- What the engine wants to know of each hit of a spell.
local function cast_facts(spell)
	spell.cast = spell.cast or { spell = tonumber(spell.facts.id) or 0, rune = spell.rune or false }
	return spell.cast
end

function parts.cast_named(name)
	local spell = name and names[name:lower()]
	return spell and cast_facts(spell) or nil
end

function parts.spell_number(name)
	local spell = names[name:lower()]
	return spell and tonumber(spell.facts.id)
end

-- Whether the vocation of a player can make a rune by itself.
local function makes_rune(player, spell)
	local maker = names[spell.facts.name:lower()]
	return maker ~= nil and maker.facts.vocations ~= nil
		and maker.facts.vocations[player:getVocation():getName():lower()] == true
end

-- Runs the script and takes the cost if it worked.
local function cast(spell, player, variant, text)
	local before, cast_before = combat.casting, combat.cast
	combat.casting = not spell.rune and casting(player) or nil
	combat.cast = cast_facts(spell)
	if spell.rune then
		combat.runic = native.runic_mastery(player, makes_rune(player, spell))
	end
	if type(variant) == "table" then
		variant.cast = combat.cast
	end
	local ok, result = pcall(spell.run, player, variant, false)
	combat.casting, combat.cast, combat.runic = before, cast_before, nil
	if not ok then
		error(result, 0)
	elseif result == false then
		return false
	end
	if native.creature(player, "name") then
		local kind = spell.facts.monkSpellType
		if kind == MonkSpell_Spender then
			local spent = native.spend_harmony(player)
			if spent > 0 then
				native.shorten_waits(player, parts.spells_of(MonkSpell_Builder), 2000 * spent)
			end
		elseif kind == MonkSpell_Builder then
			native.build_harmony(player, 1)
		end
		native.pay_cast(player, spell.rules)
		if text then
			native.chant(player, text)
		end
	end
	return true
end

local FIND_PERSON = 20 -- "exiva"

-- Who or what a spell a player says is for. Nothing when it is not possible.
local function aim(spell, player, param)
	local facts = spell.facts
	if facts.isSelfTarget then
		return Variant(player:getId())
	elseif facts.needTarget or facts.needCasterTargetOrDirection then
		local target
		if param and facts.hasPlayerNameParam then
			target = Player(param)
			if not target or native.hides_from(target, player) then
				fizzle(player, "A player with this name is not online.")
				return
			end
		else
			target = old(native.target_of(player))
		end
		if not target then
			if facts.needCasterTargetOrDirection then
				return ahead(player)
			end
			fizzle(player, "You can only use it on creatures.")
			return
		end
		if facts.allowOnSelf == false and target == player then
			fizzle(player, "Sorry, not possible.")
			return
		end
		local at = target:getPosition()
		if not native.may_cast_at(player, spell.rules, at.x, at.y, at.z) then
			return
		end
		return Variant(target:getId())
	elseif facts.hasParams then
		if facts.id == FIND_PERSON and param then
			local sought = Player(param)
			-- One of the staff is not even said to be here.
			if sought and not sought:getGroup():getAccess() and not native.may_find(player, sought) then
				native.tell(player, "trade", "The character you are trying to find with Exiva is currently protected from your spell.")
				player:getPosition():sendMagicEffect(CONST_ME_POFF)
				return
			end
		end
		local variant = Variant(param or "")
		if not facts.needDirection then
			return variant
		end
		variant.pos = ahead(player).pos
		return variant
	elseif facts.needDirection then
		return ahead(player)
	end
	return Variant(player:getPosition())
end

local function say_spell(spell, player, param, text)
	local facts = spell.facts
	if facts.isEnabled == false then
		return true
	end
	if not suits(player, spell) then
		fizzle(player, "Your vocation cannot use this spell.")
		return true
	end
	if facts.needLearn and not player:hasLearnedSpell(facts.name) then
		fizzle(player, "You need to learn this spell first.")
		return true
	end
	if not native.may_cast(player, spell.rules) then
		return true
	end
	local variant = aim(spell, player, param)
	if variant then
		cast(spell, player, variant, text)
	end
	return true
end

-- The words of a spell, with what comes after them for those that take it.
-- Says whether it was one.
function kinetix.hooks.say(who, text)
	local said = text:lower():gsub("%s+", " "):match("^%s*(.-)%s*$")
	local start, rest = said, nil
	while start and #start > 0 do
		local spell = #start <= longest and words[start]
		if spell then
			local param
			if rest then
				if not spell.facts.hasParams then
					return false
				end
				param = rest:match('^"([^"]*)"?$') or rest:match("^[^%s\"]+$")
				if not param then
					return false
				end
			end
			if not kinetix.can_run(spell.number) then
				native.log("debug", spell.facts.name .. " cannot be cast yet")
				native.tell(who, "failure", "This spell is not available yet.")
				return true
			end
			return say_spell(spell, old(who), param, text)
		end
		start = start:match("^(.*) [^ ]+$")
		rest = start and said:sub(#start + 2)
	end
	return false
end

local uncast = {} -- told about already

-- A monster casts one of these.
function kinetix.hooks.cast(who, target, name, least, most)
	local spell = runes[name:lower()] or names[name:lower()]
	if not spell or not kinetix.can_run(spell.number) then
		if not uncast[name] then
			uncast[name] = true
			native.log("warn", ("monsters cannot cast '%s': %s"):format(name, spell and "it needs what does not exist yet" or "nobody made it"))
		end
		return
	end
	local creature, facts, variant = old(who), spell.facts, nil
	target = old(target)
	if not creature then
		return
	end
	if facts.isSelfTarget then
		variant = Variant(creature:getId())
	elseif facts.needTarget or facts.needCasterTargetOrDirection then
		if target then
			variant = Variant(target:getId())
		elseif facts.needCasterTargetOrDirection then
			variant = ahead(creature)
		else
			return
		end
	elseif facts.needDirection then
		variant = ahead(creature)
	else
		variant = Variant(creature:getPosition())
	end
	local before = combat.amount
	combat.amount = (least > 0 or most > 0) and { least, most } or nil
	local ok, reason = pcall(spell.run, creature, variant)
	combat.amount = before
	if not ok then
		error(reason, 0)
	end
end

-- Spells with words that a player may use.
function Player:getInstantSpells()
	local list = {}
	for _, spell in pairs(names) do
		local facts = spell.facts
		if facts.words and facts.words:sub(1, 1) ~= "#" and suits(self, spell) then
			list[#list + 1] = {
				name = facts.name, words = facts.words, level = facts.level or 0, mlevel = facts.magicLevel or 0,
				mana = facts.mana or 0, manapercent = facts.manaPercent or 0,
			}
		end
	end
	table.sort(list, function(one, other)
		return one.name < other.name
	end)
	return list
end

-- "druids and sorcerers", for the text of a rune.
local function plural_of(vocations)
	local list = {}
	for name in pairs(vocations or {}) do
		-- Those promoted go without saying.
		if not name:find(" ") then
			list[#list + 1] = name .. "s"
		end
	end
	table.sort(list)
	if #list < 2 then
		return list[1] or ""
	end
	return table.concat(list, ", ", 1, #list - 1) .. " and " .. list[#list]
end

function parts.has_spell(name)
	return (names[name:lower()] or runes[name:lower()]) ~= nil
end

local function use_rune(spell, player, item, target, x, y, z)
	if not suits(player, spell) then
		return fizzle(player, "Your vocation cannot use this rune.")
	end
	if not native.may_cast(player, spell.rules) or not native.may_cast_at(player, spell.rules, x, y, z) then
		return
	end
	local variant
	if spell.facts.needTarget then
		local other = target and native.class_of(target) == 0 and target or native.tile_creatures(x, y, z)[1]
		variant = other and Variant(old(other):getId())
		if not variant then
			return fizzle(player, "You can only use it on creatures.")
		end
	else
		variant = Variant(Position(x, y, z))
	end
	if not cast(spell, player, variant) then
		return
	end
	local kind = native.item(item, "type")
	if kind then
		local left = native.item(item, "count")
		native.note_supply(player, kind)
		if native.type(kind, "stackable") or left <= 1 then
			native.remove(item, 1)
		else
			native.become(item, kind, left - 1)
		end
	end
end

function Spell:register()
	local facts, run = self.facts, self.run
	if not facts.name or type(run) ~= "function" then
		error("the spell has no name or no onCastSpell", 2)
	end
	local list = self.rune and runes or names
	list[facts.name:lower()] = self
	self.rules = rules_of(self)
	if self.rune then
		self.number = kinetix.keep(function(player, item, _, _, _, target, x, y, z)
			use_rune(self, old(player), item, target, x, y, z)
			return true
		end, run)
		native.note_rune(facts.runeId, facts.level or 0, facts.magicLevel or 0, plural_of(facts.vocations))
		native.answer("use", "type", facts.runeId, self.number, true)
		return true
	end
	self.number = kinetix.keep(run)
	if facts.id then
		local who = {}
		for name in pairs(facts.vocations or {}) do
			who[#who + 1] = name
		end
		native.note_spell(self.rules, who, facts.needLearn and "spell." .. facts.name:lower() or nil)
	end
	local said = facts.words and facts.words:lower()
	-- Those of monsters have words nobody can say.
	if said and said ~= "" and said:sub(1, 1) ~= "#" then
		words[said] = words[said] or self
		longest = math.max(longest, #said)
	end
	return true
end

----------------------------------------------------------------------- weapons

local weapons = {}

local Weapon, weapon_meta
Weapon, weapon_meta = classes.make("Weapon", nil, function()
	return setmetatable({ ids = {} }, weapon_meta)
end)
weapon_meta.has_objects = true

for name in pairs(classes.known.Weapon) do
	-- What the items file already says.
	Weapon[name] = function()
		return true
	end
end

function Weapon:id(...)
	for _, id in ipairs({ ... }) do
		table.insert(self.ids, id)
	end
	return true
end

function Weapon:register()
	local run = rawget(self, "onUseWeapon")
	if type(run) ~= "function" then
		return true
	end
	local number = kinetix.keep(run)
	for _, id in ipairs(self.ids) do
		weapons[id] = { run = run, number = number }
	end
	return true
end

function parts.finish_weapons()
	for id, weapon in pairs(weapons) do
		if kinetix.can_run(weapon.number) then
			native.script_weapon(id)
		end
	end
end

function kinetix.hooks.weapon(who, target, id)
	target = old(target)
	if weapons[id] and target then
		weapons[id].run(old(who), Variant(target:getId()))
	end
end
