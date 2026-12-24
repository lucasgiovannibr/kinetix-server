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

local function player_of(value)
	local player = Player(value)
	if not player and type(value) ~= "string" and type(value) ~= "number" then
		error("a player is expected", 3)
	end
	return player
end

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
	from, to = player_of(from), player_of(to)
	return from ~= nil and to ~= nil and (native.transfer(from, to, amount_of(amount)))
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

-- The right spelling of a name. Only of who is in the world: nobody else can
-- be given money yet.
function Game.getNormalizedPlayerName(name)
	local player = type(name) == "string" and Player(name)
	return player and player:getName() or nil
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

-- Scripts look whether these exist before they mark the creatures of a task.
for _, name in ipairs({ "setRaceIconOverlay", "clearRaceIconOverlays", "refreshVisibleCreatureIcons" }) do
	parts.classes.known.Player[name] = nil
end

local money = { amount_of = amount_of }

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
