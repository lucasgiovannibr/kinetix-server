-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Hirelings: what they answer, and what the store of Canary asks about them.
-- The engine keeps them: each one is the lamp it lives in.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

local hirelings = {}

local LAMP = 29432
local JOBS, DRESSES = "hireling-skills", "hireling-outfits"

---------------------------------------------------------------------- goods

-- The names of what they trade, in the order they tell them, and the things.
local categories, goods = {}, {}

for _, category in ipairs(parts.hireling_goods) do
	local name, list = category[1], {}
	for kind, price, pays, amount in category[2]:gmatch("(%d+):(%d+):?(%d*)/?(%d*)") do
		list[#list + 1] = {
			clientId = tonumber(kind), buy = tonumber(price), sell = tonumber(pays), subType = tonumber(amount),
		}
	end
	categories[#categories + 1], goods[name] = name, list
end

-- Without the job they only have this.
local COMMON = "various"

-------------------------------------------------------------------- service

local GOLD_FOR_ANY, GOLD_FOR_ONE = 15000, 90000
-- What comes without choosing. One time in six the player chooses among the
-- others.
local ANY_DISH = { 29412, 29413, 29414, 29415, 29416 }
local BOOSTS = { magic = 29410, melee = 29411, shielding = 29408, distance = 29409 }
-- The price of a chosen one was told with the update of winter 2023
-- (tibia.com). ASSUMED(15.40): that of any other, told by players, and the
-- words, from Canary.
local DISHES = {
	{ 29412, "chilli con carniphila", "Oh yes, very spicy chilly combined with delicious minced carniphila meat and a side dish of fine salad!" },
	{ 29413, "svargrond salmon filet", "Aaah, the northern cuisine! A catch of fresh salmon right from the coast Svargrond is the base of this extraordinary fish dish." },
	{ 29414, "carrion casserole", "A traditional and classy meal. A beefy casserole which smells far better than it sounds!" },
	{ 29415, "consecrated beef", "A tasty chunk of juicy beef with an aromatic sauce and parsley potatoes, mmh!" },
	{ 29408, "roasted wyvern wings", "Oh yes, a tasty roasted wings to make you even tougher and skilled with the defensive arts." },
	{ 29409, "carrot pie", "Divine! Carrot is a well known nourishment that makes the eyes see even more sharply." },
	{ 29410, "tropical marinated tiger", "Magnifique! A tiger meat that has been marinated for several hours in magic spices." },
	{ 29411, "delicatessen salad", "Aaah, the beauty of the simple dishes! A delicate salad made of selected ingredients, capable of bring joy to the hearts of bravest warriors and their weapons." },
	{ 29416, nil, "Oooh, well... that one didn't quite turn out as it was supposed to be, I'm sorry." },
}

local WORDS = {
	greet = "It is good to see you. I'm always at your {service}.",
	farewell = "Farewell, |PLAYERNAME|, I'll be here if you need me again.",
	walk_away = "Come back soon!",
	bank = "Alright! What can I do for you and your bank business, |PLAYERNAME|?",
	food = "Hmm, yes! A variety of fine food awaits! However, a small expense of 15000 gold is expected to make "
		.. "these delicious masterpieces happen.\nFor 90000 gold I will also serve you a specific dish. Just tell "
		.. "me what it shall be: a {specific} meal or a little {surprise}.",
	boost = "Yay! I have the ingredients to make a skill boost dish. Would you rather like to boost your {magic}, "
		.. "{melee}, {shielding}, or {distance} skill?",
	no_boost = "Sorry, but you must choose a valid skill class. Would you like to boost your {magic}, {melee}, "
		.. "{shielding}, or {distance} skill?",
	stash = "Of course, here is your stash! Well-maintained and neatly sorted for your convenience!",
	common = "While I'm not a trader, I still have a collection of {various} items to sell if you like!",
	trader = "I sell a selection of {various} items, {exercise weapons}, {equipment}, {distance} weapons, {wands} "
		.. "and {rods}, {potions}, {runes}, {supplies}, {tools} and {postal} goods. Just ask!",
	lamp = "Are you sure you want me to go back to my lamp?",
	stay = "Alright then, I will be here.",
	other = "Alright then, ask me for other {services}, if you want.",
	dressed = "As you wish!",
	no_room = "Sorry, you don't have enough room on your inbox.",
	no_strength = "Sorry, but you don't have enough capacity.",
	no_gold = "Sorry, you don't have enough money.",
	untaught = "I'm not a %s and would not know how to help you with that, sorry. I can start a %s apprenticeship if "
		.. "you buy it for me in the store!",
}
local SMALL_TALK = {
	["sword of fury"] = "In my youth I dreamt to wield it! Now I wield the broom of... brooming. I guess that's the next best thing!",
	rookgaard = "What an uncivilised place without any culture.",
	excalibug = "I'll keep an eye open for it when cleaning up the things you brought home!",
}

local function named(list, last)
	local text = {}
	for index, name in ipairs(list) do
		text[index] = "{" .. name .. "}"
	end
	return table.concat(text, ", ", 1, #text - 1) .. last .. text[#text]
end

local function dish_names()
	local names = {}
	for _, dish in ipairs(DISHES) do
		names[#names + 1] = dish[2]
	end
	return named(names, ", or ")
end

--------------------------------------------------------------- conversation

local says, talks -- the handler of the library, and what each player is at

-- The words go on where the player was, if it is with the same hireling.
local function talk_of(npc, player)
	local id, other = player:getId(), npc:getId()
	local talk = talks[id]
	if not talk or talk.with ~= other then
		talk = { with = other }
		talks[id] = talk
	end
	return talk
end

local function say(npc, player, text)
	says:say((text:gsub("|PLAYERNAME|", function()
		return player:getName()
	end)), npc, player)
end

local function tell_services(npc, player, hireling)
	local offers = { "to see my {goods}" }
	if hireling.banker then
		offers[#offers + 1] = "to access your {bank} account"
	end
	if hireling.cooker then
		offers[#offers + 1] = "to order {food}"
	end
	if hireling.steward then
		offers[#offers + 1] = "to open your {stash}"
	end
	local last = #offers > 1 and " or " .. table.remove(offers) or ""
	local text = "Do you want " .. table.concat(offers, ", ") .. last .. "?"
	if native.is_master(player, npc) then
		text = text .. " If you want, I can go back to my {lamp} or maybe change my {outfit}."
	end
	say(npc, player, text)
end

-- The dish is in the box before it is paid for, and out of it again if it
-- cannot be paid.
local function serve(npc, player, dish, cost)
	local kind, inbox = ItemType(dish), player:getStoreInbox()
	if player:getMoney() + player:getBankBalance() < cost then
		return say(npc, player, WORDS.no_gold)
	elseif player:getFreeCapacity() < kind:getWeight(1) then
		return say(npc, player, WORDS.no_strength)
	end
	local item = inbox and inbox:getSize() < inbox:getCapacity() and inbox:addItem(dish, 1)
	if not item then
		player:getPosition():sendMagicEffect(CONST_ME_POFF)
		return say(npc, player, WORDS.no_room)
	end
	-- Nobody else can have it.
	item:setAttribute(ITEM_ATTRIBUTE_STORE, os.time())
	if not player:removeMoneyBank(cost) then
		item:remove()
		return say(npc, player, WORDS.no_gold)
	end
	for _, known in ipairs(DISHES) do
		if known[1] == dish then
			say(npc, player, known[3])
		end
	end
end

local answers = {}

function answers.food(npc, player, talk, message)
	if MsgContains(message, "specific") then
		talk.at = "dish"
		say(npc, player, "Which specific meal would you like? Choices are: " .. dish_names() .. ".")
	elseif MsgContains(message, "surprise") or MsgContains(message, "yes") then
		talk.at = nil
		local dish = ANY_DISH[math.random(#ANY_DISH + 1)]
		if dish then
			return serve(npc, player, dish, GOLD_FOR_ANY)
		end
		talk.at = "boost"
		say(npc, player, WORDS.boost)
	elseif MsgContains(message, "no") then
		talk.at = nil
		say(npc, player, WORDS.other)
	end
end

function answers.boost(npc, player, talk, message)
	for word, dish in pairs(BOOSTS) do
		if MsgContains(message, word) then
			talk.at = nil
			return serve(npc, player, dish, GOLD_FOR_ANY)
		end
	end
	say(npc, player, WORDS.no_boost)
end

function answers.dish(npc, player, talk, message)
	for _, dish in ipairs(DISHES) do
		if dish[2] and MsgContains(message, dish[2]) then
			talk.at = nil
			return serve(npc, player, dish[1], GOLD_FOR_ONE)
		end
	end
	say(npc, player, "I'm sorry, but that's not a valid food option. Please choose from: " .. dish_names() .. ".")
end

function answers.lamp(npc, player, talk, message)
	talk.at = nil
	if not MsgContains(message, "yes") then
		return say(npc, player, WORDS.stay)
	end
	-- It is gone right after this: words that wait would not be heard.
	npc:say(WORDS.dressed, TALKTYPE_PRIVATE_NP, true, player)
	says:removeInteraction(npc, player)
	local done, reason = native.dismiss_hireling(player, npc)
	if not done then
		player:sendCancelMessage(reason)
	end
end

function answers.bank(npc, player, _, message)
	npc:parseBank(message, npc, player, says)
	npc:parseGuildBank(message, npc, player, player:getId(), says)
	npc:parseBankMessages(message, npc, player, says)
end

local function open_shop(npc, player, category)
	local others = {}
	for _, name in ipairs(categories) do
		if name ~= category then
			others[#others + 1] = name
		end
	end
	local text = "Of course, just browse through my wares."
	if category ~= COMMON or native.hireling(npc).trader then
		text = text .. " You can also look at " .. named(others, " or ") .. "."
	end
	say(npc, player, text)
	npc:closeShopWindow(player)
	npc:openShopWindowTable(player, goods[category])
end

-- The whole words come first, so that `exercise weapons` is not another one.
local function category_in(message)
	message = message:lower()
	if goods[message] then
		return message
	end
	for _, name in ipairs(categories) do
		if MsgContains(message, name) then
			return name
		end
	end
end

local BANK_WORDS = { "bank", "balance", "deposit", "withdraw", "transfer" }

local function wants_bank(message)
	for _, word in ipairs(BANK_WORDS) do
		if MsgContains(message, word) then
			return word
		end
	end
end

local function untaught(npc, player, job)
	say(npc, player, WORDS.untaught:format(job, job))
end

-- What can be asked at any time, unless something is being answered.
local function ask(npc, player, talk, message, hireling)
	local bank_word = wants_bank(message)
	if bank_word then
		if not hireling.banker then
			return untaught(npc, player, "banker")
		end
		talk.at = "bank"
		if bank_word ~= "bank" or MsgContains(message, "guild") then
			return answers.bank(npc, player, talk, message)
		end
		says:setTopic(player:getId(), 0)
		return say(npc, player, WORDS.bank)
	end
	if MsgContains(message, "food") then
		if not hireling.cooker then
			return untaught(npc, player, "cooker")
		end
		talk.at = "food"
		return say(npc, player, WORDS.food)
	elseif MsgContains(message, "stash") then
		if not hireling.steward then
			return untaught(npc, player, "steward")
		end
		say(npc, player, WORDS.stash)
		player:openStash(true)
		local count = player:getStashCount()
		return player:sendTextMessage(MESSAGE_FAILURE, ("Your supply stash contains %d item%s."):format(count, count == 1 and "" or "s"))
	elseif MsgContains(message, "goods") or MsgContains(message, "trade") or MsgContains(message, "offer") then
		return say(npc, player, hireling.trader and WORDS.trader or WORDS.common)
	elseif MsgContains(message, "service") then
		return tell_services(npc, player, hireling)
	end
	if native.is_master(player, npc) then
		if MsgContains(message, "lamp") then
			talk.at = "lamp"
			return say(npc, player, WORDS.lamp)
		elseif MsgContains(message, "outfit") then
			say(npc, player, WORDS.dressed)
			return native.show_hireling_looks(player, npc)
		end
	end
	local category = category_in(message)
	if category then
		if category ~= COMMON and not hireling.trader then
			return untaught(npc, player, "trader")
		end
		return open_shop(npc, player, category)
	end
	for word, text in pairs(SMALL_TALK) do
		if MsgContains(message, word) then
			return say(npc, player, text)
		end
	end
	return false
end

local function heard(npc, player, _, message)
	local hireling = native.hireling(npc)
	if not hireling or not says:checkInteraction(npc, player) then
		return false
	end
	local talk = talk_of(npc, player)
	-- The bank goes back to nothing when something was done, and stays open.
	local is_free = not talk.at or talk.at == "bank" and (says:getTopic(player:getId()) or 0) == 0
	if is_free and ask(npc, player, talk, message, hireling) ~= false then
		return true
	end
	local answer = answers[talk.at]
	if answer then
		answer(npc, player, talk, message)
	end
	return true
end

local function add_kind()
	local kind = Game.createNpcType("Hireling")
	local keywords = KeywordHandler:new()
	says, talks = NpcHandler:new(keywords), {}

	function kind.onSay(npc, creature, type, message)
		says:onSay(npc, creature, type, message)
	end
	function kind.onCloseChannel(npc, creature)
		says:onCloseChannel(npc, creature)
	end
	function kind.onThink(npc, interval)
		says:onThink(npc, interval)
	end
	function kind.onBuyItem(npc, player, item, sub_type, amount, ignores, in_bags)
		npc:sellItem(player, item, amount, sub_type, 0, ignores, in_bags)
	end
	function kind.onSellItem(_, player, _, _, amount, _, name, price)
		player:sendTextMessage(MESSAGE_TRADE, ("Sold %ix %s for %i gold."):format(amount, name, price))
	end

	says:setMessage(MESSAGE_GREET, WORDS.greet)
	says:setMessage(MESSAGE_FAREWELL, WORDS.farewell)
	says:setMessage(MESSAGE_WALKAWAY, WORDS.walk_away)
	says:setCallback(CALLBACK_MESSAGE_DEFAULT, heard)
	says:setCallback(CALLBACK_REMOVE_INTERACTION, function(npc, player)
		talks[player:getId()] = nil
		npc:closeShopWindow(player)
		return true
	end)
	says:addModule(FocusModule:new(), "Hireling", true, true, false)
	-- Each one has its own name and clothes, written on its lamp.
	kind:register({
		name = "Hireling",
		description = "a hireling",
		health = 100,
		maxHealth = 100,
		walkInterval = 0,
		walkRadius = 2,
		outfit = { lookType = 1107 },
		flags = { floorchange = false, profession = "hireling" },
		speechBubble = SPEECHBUBBLE_HIRELING,
	})
end

----------------------------------------------------------------- the store

-- What the store knows as a hireling. It is looked for each time: it may be
-- gone, or have another name.
local handle, handle_meta = {}, {}

local function facts_of(self)
	local player = Player(rawget(self, "owner"))
	for _, facts in ipairs(player and native.hirelings(player) or {}) do
		if facts.number == rawget(self, "number") then
			return facts, player
		end
	end
end

-- The client gives this number back, in 4 bytes.
function handle:getId()
	return rawget(self, "number") % 2 ^ 32
end

function handle:getOwnerId()
	local player = Player(rawget(self, "owner"))
	return player and player:getGuid()
end

function handle:getName()
	return self.name
end

function handle_meta.__index(self, key)
	if handle[key] then
		return handle[key]
	end
	local facts = facts_of(self)
	if not facts then
		return nil
	elseif key == "active" then
		return facts.works and 1 or 0
	elseif key == "name" then
		return facts.name
	elseif key == "sex" then
		return facts.male and HIRELING_SEX.MALE or HIRELING_SEX.FEMALE
	elseif key == "looktype" then
		return facts.look
	end
end

function handle_meta.__newindex(self, key, value)
	local facts, player = facts_of(self)
	if not facts then
		error("this hireling is gone", 2)
	elseif key == "name" then
		native.rename_hireling(player, facts.number, tostring(value))
	elseif key == "sex" then
		if facts.male ~= (value == HIRELING_SEX.MALE) then
			native.change_hireling_sex(player, facts.number)
		end
	elseif key ~= "looktype" then -- its look goes along with the sex
		error("scripts cannot change this of a hireling: " .. tostring(key), 2)
	end
end

local function handle_of(player, number)
	return setmetatable({ owner = player:getId(), number = number }, handle_meta)
end

local player_calls = {}

function player_calls:getHirelings()
	local list = {}
	for index, facts in ipairs(native.hirelings(self)) do
		list[index] = handle_of(self, facts.number)
	end
	return list
end

function player_calls:getHirelingsCount()
	return #native.hirelings(self)
end

function player_calls:hasHirelings()
	return self:getHirelingsCount() > 0
end

function player_calls:addNewHireling(name, sex)
	local number, reason = native.hire(self, tostring(name), sex == HIRELING_SEX.MALE)
	if not number then
		self:sendTextMessage(MESSAGE_FAILURE, reason)
		return false
	end
	return handle_of(self, number)
end

function player_calls:findHirelingLamp(id)
	for _, facts in ipairs(native.hirelings(self)) do
		if facts.number % 2 ^ 32 == id then
			return classes.old(native.hireling_lamp(self, facts.number))
		end
	end
end

function player_calls:enableHirelingSkill(name)
	self:kv():scoped(JOBS):set(name, true)
	native.teach_hirelings(self)
end

-- One dress is for one hireling. What Canary saved only tells that there is
-- one.
local function dresses(player, name)
	local owned = player:kv():scoped(DRESSES):get(name)
	return type(owned) == "number" and owned or owned and 1 or 0
end

-- Whether there is one for each hireling already.
function player_calls:hasHirelingOutfit(name)
	local owned = dresses(self, name)
	return owned > 0 and owned >= self:getHirelingsCount()
end

function player_calls:enableHirelingOutfit(name)
	self:kv():scoped(DRESSES):set(name, dresses(self, name) + 1)
end

local function by_number(id)
	for _, player in ipairs(Game.getPlayers()) do
		for _, facts in ipairs(native.hirelings(player)) do
			if facts.number % 2 ^ 32 == id then
				return handle_of(player, facts.number)
			end
		end
	end
end

function hirelings.after_library()
	for name, call in pairs(player_calls) do
		Player[name] = call
		classes.own(call)
	end
	local clear = Player.clearAllHirelingStats
	function Player:clearAllHirelingStats()
		clear(self)
		native.teach_hirelings(self)
	end
	classes.own(Player.clearAllHirelingStats)
	classes.replace("getHirelingById", by_number)
	-- They are saved along with the house and with the player.
	classes.replace("SaveHirelings", function() end)
	classes.replace("HirelingsInit", function() end)
end

function hirelings.after_scripts()
	-- Without the library of conversations there is nobody to hire.
	if not (KeywordHandler and NpcHandler) then
		return
	end
	add_kind()
	local lamp = Action()
	function lamp.onUse(player, item)
		local done, reason = native.summon_hireling(player, item)
		if not done then
			player:getPosition():sendMagicEffect(CONST_ME_POFF)
			player:sendTextMessage(MESSAGE_FAILURE, reason)
		end
		return true
	end
	lamp:id(LAMP)
	lamp:register()
	kinetix.listen("startup", native.settle_hirelings, function() end)
end

return hirelings
