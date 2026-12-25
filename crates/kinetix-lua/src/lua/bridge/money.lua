-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Coins and the bank, with the names of Canary.
local kinetix, parts = ...
local native = kinetix.native

-- A whole amount of gold; scripts bring some with parts, from discounts.
local function amount_of(value)
	value = tonumber(value)
	if not value or value ~= value or value < 0 or value > 2 ^ 53 then
		error("an amount of gold is expected", 3)
	end
	return math.floor(value)
end

local money = { amount_of = amount_of }

local function player_of(value)
	local player = Player(value)
	if not player and type(value) ~= "string" and type(value) ~= "number" then
		error("a player is expected", 3)
	end
	return player
end

------------------------------------------------- names of who may be away

-- Scripts expect to know at once if a name exists, but only the database does
-- and the game does not wait for it. So a script that asks about someone who
-- is away stops there, before it did anything, and runs again from the start
-- once the answer is known.
local KEPT = 120 -- seconds an answer is good for
local UNKNOWN = {} -- the error that stops the script
local known = {} -- by name in small letters
local waiting = {} -- { who, name, run }
local asking -- the player the running script deals with

function money.with_names(who, run)
	local before = asking
	asking = who
	local ok, problem = pcall(run)
	asking = before
	if ok then
		return
	elseif problem ~= UNKNOWN then
		error(problem, 0)
	end
	waiting[#waiting + 1] = { who = who, name = UNKNOWN.name, run = run }
end

-- Who has a name: { character, name, vocation }.
local function whom(name)
	local player = type(name) == "string" and Player(name)
	if player then
		return { character = native.creature(player, "character"), name = player:getName(), vocation = native.creature(player, "vocation") }
	elseif type(name) ~= "string" then
		return nil
	end
	local key = name:match("^%s*(.-)%s*$"):lower()
	local found = known[key]
	if found and found.at + KEPT > os.time() then
		return found.character and found or nil
	elseif asking and native.seek_name(asking, key) then
		UNKNOWN.name = key
		error(UNKNOWN, 0)
	end
	return nil
end

function kinetix.hooks.named(who, name, character, right, vocation)
	local now = os.time()
	for key, it in pairs(known) do
		if it.at + KEPT <= now then
			known[key] = nil
		end
	end
	known[name] = { character = character, name = right, vocation = vocation, at = now }
	local ready, rest = {}, {}
	for _, it in ipairs(waiting) do
		local list = it.who == who and it.name == name and ready or rest
		-- Who left does not deal with anyone any more.
		if native.creature(it.who, "name") then
			list[#list + 1] = it
		end
	end
	waiting = rest
	for _, it in ipairs(ready) do
		money.with_names(it.who, it.run)
	end
end

-- The right spelling of a name.
function Game.getNormalizedPlayerName(name)
	local found = whom(name)
	return found and found.name
end

----------------------------------------------------------------------- gold

function Player:getMoney()
	return native.purse(self) or 0
end

function Player:addMoney(amount)
	native.earn(self, amount_of(amount))
	return true
end

-- Takes coins and, unless `with_bank` is false, the rest from the bank; all or nothing.
function Player:removeMoney(amount, _, with_bank)
	return (native.pay(self, amount_of(amount), with_bank ~= false))
end

function Player:getBankBalance()
	return native.bank(self) or 0
end

function Player:setBankBalance(amount)
	native.set_bank(self, amount_of(amount))
	return true
end

parts.classes.metas.Bank.has_objects = true

function Bank.balance(who)
	local player = player_of(who)
	return player and native.bank(player) or 0
end

function Bank.hasBalance(who, amount)
	return Bank.balance(who) >= amount_of(amount)
end

function Bank.credit(who, amount)
	local player = player_of(who)
	if not player then
		return false
	end
	native.set_bank(player, native.bank(player) + amount_of(amount))
	return true
end

function Bank.debit(who, amount)
	local player = player_of(who)
	return player ~= nil and (native.debit(player, amount_of(amount)))
end

function Bank.transfer(from, to, amount)
	from = player_of(from)
	local there = player_of(to)
	if not from then
		return false
	elseif there then
		return (native.transfer(from, there, amount_of(amount)))
	end
	local away = whom(to)
	return away ~= nil and (native.send_money(from, away.character, away.vocation, amount_of(amount)))
end

function Bank.deposit(who, amount, destination)
	local player = player_of(who)
	if not player then
		return false
	end
	amount = amount_of(amount or native.purse(player))
	if destination == nil or destination == who then
		return (native.deposit(player, amount))
	end
	destination = player_of(destination)
	return destination ~= nil and native.deposit(player, amount)
		and (native.transfer(player, destination, amount))
end

function Bank.withdraw(who, amount, source)
	if source ~= nil and source ~= who then
		error("Bank.withdraw from another does not exist in Kinetix yet", 2)
	end
	local player = player_of(who)
	return player ~= nil and (native.withdraw(player, amount_of(amount)))
end

function Player:getFreeBackpackSlots()
	return native.creature(self, "free_places") or 0
end

---------------------------------------------------------- points of the tasks

local POINTS, INVESTED = "task.points", "task.invested"
-- ASSUMED(15.40): the client knows them by this number, as Canary sends it.
local POINTS_RESOURCE = 0x32

function Player:getTaskHuntingPoints()
	return native.data(self, POINTS) or 0
end

local function set_points(player, points)
	native.set_data(player, POINTS, points)
	local message = NetworkMessage()
	message:addByte(0xEE)
	message:addByte(POINTS_RESOURCE)
	message:addU64(points)
	message:sendToPlayer(player)
end

function Player:addTaskHuntingPoints(amount, refund)
	amount = amount_of(amount)
	set_points(self, self:getTaskHuntingPoints() + amount)
	if refund then
		native.set_data(self, INVESTED, math.max(0, (native.data(self, INVESTED) or 0) - amount))
	end
	return amount
end

-- What an administrator takes does not count as invested.
function Player:removeTaskHuntingPoints(amount, invested)
	amount = amount_of(amount)
	local left = self:getTaskHuntingPoints() - amount
	if left < 0 then
		return false
	end
	set_points(self, left)
	if invested ~= false then
		native.set_data(self, INVESTED, (native.data(self, INVESTED) or 0) + amount)
	end
	return true
end


-- The library of Canary takes from the purse and from the bank in two steps;
-- here it is one.
local function pay_with_bank(self, amount)
	amount = amount_of(amount)
	local purse = native.purse(self) or 0
	if not native.pay(self, amount, true) then
		return false
	end
	if amount > purse then
		self:sendTextMessage(MESSAGE_TRADE, ("Paid %s from inventory and %s gold from bank account. Your account balance is now %s gold."):format(FormatNumber(purse), FormatNumber(amount - purse), FormatNumber(native.bank(self))))
	elseif amount > 0 then
		self:sendTextMessage(MESSAGE_TRADE, ("Paid %d gold from inventory."):format(amount))
	end
	return true
end

function money.take_over()
	Player.removeMoneyBank = pay_with_bank
	parts.classes.own(pay_with_bank)
end

return money
