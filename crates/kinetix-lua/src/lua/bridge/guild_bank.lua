-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What bankers say about the gold of a guild. The conversation of Canary does
-- not understand "guild deposit 500", refuses who has the gold and never tells
-- how much is being withdrawn.
local _, parts = ...
local guild_bank = {}

-- Where the conversation is. The numbers are those of Canary, so that they
-- are not taken for another one.
local AMOUNT, YES_DEPOSIT, YES_WITHDRAW, WHICH_GUILD, YES_TRANSFER = 122, 123, 125, 127, 128
local HIGHEST = 2 ^ 32 - 1
local NOT_ENOUGH = "There is not enough gold on your guild account."
local RECEIPT, FAILED_RECEIPT = 19598, 19599
local RECEIPT_TEXT = "Date: %s\nType: %s\nGold Amount: %d\nReceipt Owner: %s\nRecipient: %s\n\n%s"

-- What each player is about to do.
local plans = {}

local kinds = {
	deposit = {
		ask = "Please tell me how much gold it is you would like to deposit into your guild account.",
		sure = "Would you really like to deposit %d gold to your {guild account}?",
		done = "Alright, we have placed an order to deposit the amount of %d gold to your guild account. Please check your inbox for confirmation.",
		title = "Guild Deposit",
		confirm = YES_DEPOSIT,
	},
	withdraw = {
		ask = "Please tell me how much gold you would like to withdraw from your guild account.",
		sure = "Are you sure you wish to withdraw %d gold from your guild account?",
		done = "We placed an order to withdraw %d gold from your guild account. Please check your inbox for confirmation.",
		title = "Guild Withdraw",
		confirm = YES_WITHDRAW,
		officers = "Only guild leaders or vice leaders can withdraw money from the guild account.",
	},
	transfer = {
		ask = "Please tell me the amount of gold you would like to transfer to a guild.",
		sure = "So you would like to transfer %d gold from your guild account to guild %s?",
		done = "We have placed an order to transfer %d gold from your guild account to guild %s. Please check your inbox for confirmation.",
		title = "Guild to Guild Transfer",
		confirm = YES_TRANSFER,
		officers = "Only guild leaders or vice leaders can transfer money from the guild account.",
	},
}

local function amount_in(message)
	local amount = tonumber(message:match("%d+"))
	return amount and amount > 0 and amount <= HIGHEST and amount or nil
end

local function send_receipt(player, guild, plan, done)
	local receipt = Game.createItem(done and RECEIPT or FAILED_RECEIPT)
	local mine = plan.kind == kinds.deposit and "bank" or "guild"
	local recipient = plan.kind == kinds.withdraw and player:getName() or plan.to or guild:getName()
	receipt:setAttribute(ITEM_ATTRIBUTE_TEXT, RECEIPT_TEXT:format(
		os.date("%d. %b %Y - %H:%M:%S"), plan.kind.title, plan.amount, player:getName() .. " of " .. guild:getName(), recipient,
		done and "We are happy to inform you that your transfer request was successfully carried out."
			or ("We are sorry to inform you that we could not fulfill your request, due to a lack of the required sum on your %s account."):format(mine)
	))
	local inbox = player:getInbox()
	if inbox then
		inbox:addItemEx(receipt, INDEX_WHEREEVER, FLAG_NOLIMIT)
	end
end

local function carry_out(player, guild, plan)
	if plan.kind == kinds.deposit then
		return Bank.transfer(player, guild, plan.amount)
	elseif player:getGuildLevel() < 2 then
		return false
	elseif plan.kind == kinds.withdraw then
		return Bank.transfer(guild, player, plan.amount)
	end
	return Bank.transferToGuild(guild, plan.to, plan.amount)
end

-- Goes on with a plan: asks for what is missing, or whether it is right.
local function go_on(player, guild, plan)
	if not plan.amount then
		return AMOUNT, plan.kind.ask
	elseif plan.kind == kinds.deposit and not Bank.hasBalance(player, plan.amount) then
		return 0, "You do not have enough gold."
	elseif plan.kind ~= kinds.deposit and not Bank.hasBalance(guild, plan.amount) then
		return 0, NOT_ENOUGH
	elseif plan.kind == kinds.transfer and not plan.to then
		return WHICH_GUILD, ("Which guild would you like to transfer %d gold to?"):format(plan.amount)
	end
	return plan.kind.confirm, plan.kind.sure:format(plan.amount, plan.to)
end

-- Tells where the conversation goes and what is answered, if it is about this.
local function answer(player, topic, message)
	local guild = player:getGuild()
	local lower = message:lower()
	local word = MsgContains(message, "guild") and lower:match("guild%s+(%a+)")
	local kind = kinds[word]
	if word == "balance" then
		return 0, guild and ("Your guild account balance is %d gold."):format(Bank.balance(guild)) or "You are not a member of a guild."
	elseif kind then
		if not guild then
			return 0, kind == kinds.deposit and "You are not a member of a guild." or "I am sorry but it seems you are currently not in any guild."
		elseif kind.officers and player:getGuildLevel() < 2 then
			return 0, kind.officers
		end
		local plan = { kind = kind, amount = amount_in(message) }
		if kind == kinds.transfer then
			plan.to = Game.getNormalizedGuildName(message:match("%s[Tt][Oo]%s+(.-)%s*$"))
			if plan.to == guild:getName() then
				return 0, "This is the account the gold is on."
			end
		end
		plans[player:getId()] = plan
		return go_on(player, guild, plan)
	end

	local plan = plans[player:getId()]
	if not plan or not guild then
		return nil
	elseif topic == AMOUNT then
		plan.amount = amount_in(message)
		if not plan.amount then
			return 0, plan.kind == kinds.deposit and "You do not have enough gold." or NOT_ENOUGH
		end
		return go_on(player, guild, plan)
	elseif topic == WHICH_GUILD then
		plan.to = Game.getNormalizedGuildName(message)
		if not plan.to then
			return 0, "This guild does not exist."
		elseif plan.to == guild:getName() then
			return 0, "This is the account the gold is on."
		end
		return go_on(player, guild, plan)
	elseif topic == plan.kind.confirm then
		plans[player:getId()] = nil
		if not MsgContains(message, "yes") then
			return 0, "As you wish. Is there something else I can do for you?"
		end
		send_receipt(player, guild, plan, carry_out(player, guild, plan))
		return 0, plan.kind.done:format(plan.amount, plan.to)
	end
end

-- The library of conversations was just loaded.
function guild_bank.after_library()
	if not Npc.parseGuildBank then
		return
	end
	function Npc:parseGuildBank(message, npc, creature, number, handler)
		local topic, text = answer(Player(creature), handler:getTopic(number), message)
		if text then
			handler:say(text, npc, creature)
			handler:setTopic(number, topic)
		end
		return text ~= nil
	end
	parts.classes.own(Npc.parseGuildBank)
end

return guild_bank
