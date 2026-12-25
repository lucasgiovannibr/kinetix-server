-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Guilds as Canary's scripts know them. An object holds only the number of
-- the guild. Who belongs to one is decided on the website, so scripts cannot
-- change that.
local kinetix, parts = ...
local native = kinetix.native
local classes = parts.classes

local meta = classes.metas.Guild
meta.has_objects = true
meta.__eq = function(one, other)
	return one.number == other.number
end

local function guild(number)
	return number and setmetatable({ number = number }, meta) or nil
end

local function is_guild(value)
	-- Scripts and this see the methods, not the metatable.
	return type(value) == "table" and getmetatable(value) == Guild
end

function Player:getGuild()
	return guild(native.guild_of(self))
end

-- 1 for members, 2 for vice leaders, 3 for the leader and 0 without a guild.
function Player:getGuildLevel()
	return (native.guild_seat(self)) or 0
end

function Player:getGuildNick()
	local _, nick = native.guild_seat(self)
	return nick or ""
end

function Player:openChannel(number)
	return native.offer_channel(self, number)
end

function Guild:getId()
	return self.number
end

function Guild:getName()
	return (native.guild(self.number))
end

function Guild:getMotd()
	local _, motto = native.guild(self.number)
	return motto
end

function Guild:setMotd(text)
	local _, motto = native.guild(self.number)
	if text ~= motto then
		native.guild_motto(self.number, text)
	end
	return true
end

function Guild:getBankBalance()
	local _, _, gold = native.guild(self.number)
	return gold or 0
end

function Guild:setBankBalance(gold)
	native.guild_bank(self.number, parts.money.amount_of(gold))
	return true
end

function Guild:getMembersOnline()
	return classes.all(native.guild_people(self.number))
end

local function find_rank(self, fits)
	local index = 0
	while true do
		local id, level, name = native.guild_rank(self.number, index)
		if not id then
			return nil
		end
		if fits(id, level) then
			return { id = id, level = level, name = name }
		end
		index = index + 1
	end
end

function Guild:getRankById(wanted)
	return find_rank(self, function(id)
		return id == wanted
	end)
end

function Guild:getRankByLevel(wanted)
	return find_rank(self, function(_, level)
		return level == wanted
	end)
end

function Game.getNormalizedGuildName(name)
	local found = type(name) == "string" and guild(native.guild_named(name))
	return found and found:getName() or nil
end

-- The bank works the same for players and guilds.
local balance, credit, debit, transfer = Bank.balance, Bank.credit, Bank.debit, Bank.transfer

function Bank.balance(who)
	return is_guild(who) and who:getBankBalance() or balance(who)
end

function Bank.credit(who, amount)
	if not is_guild(who) then
		return credit(who, amount)
	end
	return who:setBankBalance(who:getBankBalance() + parts.money.amount_of(amount))
end

function Bank.debit(who, amount)
	if not is_guild(who) then
		return debit(who, amount)
	end
	local left = who:getBankBalance() - parts.money.amount_of(amount)
	return left >= 0 and who:setBankBalance(left)
end

-- Between a player and a guild, it has to be the guild of the player.
function Bank.transfer(from, to, amount)
	local gives, takes = is_guild(from), is_guild(to)
	if gives and takes then
		return (native.guild_send(from.number, to.number, parts.money.amount_of(amount)))
	elseif gives then
		to = Player(to)
		return to ~= nil and to:getGuild() == from and (native.guild_withdraw(to, parts.money.amount_of(amount)))
	elseif takes then
		from = Player(from)
		return from ~= nil and from:getGuild() == to and (native.guild_deposit(from, parts.money.amount_of(amount)))
	end
	return transfer(from, to, amount)
end

function Bank.transferToGuild(from, to, amount)
	to = is_guild(to) and to or guild(native.guild_named(to))
	return to ~= nil and Bank.transfer(from, to, amount)
end
