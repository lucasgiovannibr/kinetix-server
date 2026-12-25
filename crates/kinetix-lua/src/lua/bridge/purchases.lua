-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Buying in the store. What Canary sells and how it gives each thing comes
-- from its scripts; paying is done here. Coins are of the account, which is of
-- the website: they are taken first, then the product is given, and if that
-- fails they go back by themselves. Cosmetic tokens are of the character and
-- change hands at once.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

local purchases = {}

local BUSY = "You are making many purchases simultaneously in a few moments."
local WRONG = "Something went wrong. Your purchase has been cancelled."
local UNAVAILABLE = "This product is not available for this character."
local BOOST_DAY = "store.boost-day"
-- What the client asks for, by the first byte of the message.
local TRANSFER, HIRELING_NAME, OPEN, BUY, HISTORY, PAGE, DETAILS = 0xEF, 0xEC, 0xFA, 0xFC, 0xFD, 0xFE, 0xC9
local REGULAR_LINES, MOST_LINES = 26, 50

-- What each player is waiting for, by its number: a purchase being paid, a
-- gift, a page of the history and who may be its main character. And the names
-- it was shown to choose from.
local paying, giving, reading, choosing, shown = {}, {}, {}, {}, {}
-- The page to be shown now, and the purchase being given now.
local page, delivery

----------------------------------------------------------------------- coins

function Player:getTibiaCoins()
	return (native.coins(self))
end

function Player:getTransferableCoins()
	return (select(2, native.coins(self)))
end

function Player:getReservedCoins()
	return (select(3, native.coins(self)))
end

function Player:canUseDeathRedemption()
	return native.can_redeem(self)
end

function Player:setSex(sex)
	native.set_sex(self, sex == PLAYERSEX_MALE)
	return true
end

-- The XP boost costs more each time it is bought in a day.
function purchases.renew_boost(player, day)
	if native.data(player, BOOST_DAY) ~= day then
		native.set_data(player, BOOST_DAY, day)
		player:kv():remove("exp-boost-count")
	end
end

function purchases.arrive(player)
	native.look_at_coins(player)
end

---------------------------------------------------------------- the products

local give = {}

-- Room in the store inbox for some items, or the reason why there is not.
local function room_for(player, places, weight)
	local inbox = player:getStoreInbox()
	if not inbox then
		error({ code = 0, message = "No store inbox found." })
	end
	local free = inbox:getMaxCapacity() - #inbox:getItems(true)
	if places > free then
		error({ code = 0, message = ("Not enough free slots in your store inbox. You need %d more slot(s)."):format(places - free) })
	elseif player:getFreeCapacity() < weight then
		error({ code = 0, message = "Please make sure you have enough free capacity to hold this item." })
	end
	return inbox
end

local function is_cask(id)
	return (id >= ITEM_HEALTH_CASK_START and id <= ITEM_HEALTH_CASK_END)
		or (id >= ITEM_MANA_CASK_START and id <= ITEM_MANA_CASK_END)
		or (id >= ITEM_SPIRIT_CASK_START and id <= ITEM_SPIRIT_CASK_END)
end

-- Furniture comes in kits, all of them or none.
local function give_kits(player, offer)
	local ids = type(offer.itemtype) == "table" and offer.itemtype or { offer.itemtype }
	local count, wanted = offer.count or 1, {}
	for _, id in ipairs(ids) do
		for _ = 1, is_cask(id) and 1 or count do
			wanted[#wanted + 1] = id
		end
	end
	local inbox = room_for(player, #wanted, ItemType(ITEM_DECORATION_KIT):getWeight(1) * #wanted)
	local given = {}
	for _, id in ipairs(wanted) do
		local kit = inbox:addItem(ITEM_DECORATION_KIT, 1)
		if not kit then
			for _, before in ipairs(given) do
				before:remove()
			end
			error({ code = 0, message = "Error adding item to store inbox." })
		end
		given[#given + 1] = kit
		kit:setAttribute(ITEM_ATTRIBUTE_DESCRIPTION, "You bought this item in the Store.\nUnwrap it in your own house to create a <" .. ItemType(id):getName() .. ">.")
		kit:setCustomAttribute("unWrapId", id)
		if is_cask(id) then
			kit:setAttribute(ITEM_ATTRIBUTE_DATE, count)
		end
		if not offer.movable then
			kit:setAttribute(ITEM_ATTRIBUTE_STORE, systemTime())
		end
	end
end

-- What could not be given is not paid for.
local function give_mount(player, id)
	if player:hasMount(id) then
		error({ code = 0, message = "You already own this mount." })
	elseif not player:addMount(id) then
		error({ code = 0, message = "This mount cannot be given to you. Your purchase has been cancelled." })
	end
end

local function redeem(player)
	if not native.redeem_death(player) then
		error({ code = 1, message = "There is no recent death that can be redeemed." }) -- ASSUMED(15.40)
	end
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "The penalty of your most recent death has been reduced.") -- ASSUMED(15.40)
end

local function learn_to_give()
	local types = GameStore.OfferTypes
	-- Scripts that find these by name, as bundles do, get the ones above.
	GameStore.processHouseRelatedPurchase, GameStore.processMountPurchase = give_kits, give_mount
	GameStore.processDeathRedemptionPurchase = redeem
	for _, own in ipairs({ give_kits, give_mount, redeem }) do
		classes.own(own)
	end

	local function item(player, offer)
		GameStore.processItemPurchase(player, offer.itemtype, offer.count or 1, offer.movable, offer.setOwner)
	end
	local function outfit(player, offer)
		GameStore.processOutfitPurchase(player, offer.sexId, offer.addon)
	end
	give = {
		[types.OFFER_TYPE_ITEM] = item,
		[types.OFFER_TYPE_ITEM_UNIQUE] = item,
		[types.OFFER_TYPE_STACKABLE] = function(player, offer)
			GameStore.processStackablePurchase(player, offer.itemtype, offer.count, offer.name, offer.movable, offer.setOwner)
		end,
		[types.OFFER_TYPE_CHARGES] = function(player, offer)
			GameStore.processChargesPurchase(player, offer.itemtype, offer.name, offer.charges, offer.movable, offer.setOwner)
		end,
		[types.OFFER_TYPE_HOUSE] = give_kits,
		[types.OFFER_TYPE_ITEM_BED] = give_kits,
		[types.OFFER_TYPE_OUTFIT] = outfit,
		[types.OFFER_TYPE_OUTFIT_ADDON] = outfit,
		[types.OFFER_TYPE_MOUNT] = function(player, offer)
			give_mount(player, offer.id)
		end,
		[types.OFFER_TYPE_BUNDLE] = function(player, offer)
			GameStore.processBundlePurchase(player, offer)
		end,
		[types.OFFER_TYPE_INSTANT_REWARD_ACCESS] = function(player, offer)
			GameStore.processInstantRewardAccess(player, offer.count)
		end,
		[types.OFFER_TYPE_CHARMS] = function(player)
			GameStore.processCharmsPurchase(player)
		end,
		[types.OFFER_TYPE_BLESSINGS] = function(player, offer)
			GameStore.processSingleBlessingPurchase(player, offer.blessid, offer.count)
		end,
		[types.OFFER_TYPE_ALLBLESSINGS] = function(player, offer)
			GameStore.processAllBlessingsPurchase(player, offer.count)
		end,
		[types.OFFER_TYPE_DEATH_REDEMPTION] = redeem,
		-- The website gives it, along with the payment.
		[types.OFFER_TYPE_PREMIUM] = function() end,
		[types.OFFER_TYPE_SEXCHANGE] = function(player)
			GameStore.processSexChangePurchase(player)
		end,
		[types.OFFER_TYPE_EXPBOOST] = function(player)
			GameStore.processExpBoostPurchase(player)
			local kept = player:kv()
			local bought = tonumber(kept:get(GameStore.Kv.expBoostCount)) or 0
			kept:set(GameStore.Kv.expBoostCount, math.max(bought, 1) + 1)
		end,
		[types.OFFER_TYPE_WEEKLY_TASK_EXPANSION] = function(player)
			GameStore.processWeeklyTaskExpansion(player)
		end,
		[types.OFFER_TYPE_PREYSLOT] = function(player)
			GameStore.processPreyThirdSlot(player)
		end,
		[types.OFFER_TYPE_PREYBONUS] = function(player, offer)
			GameStore.processPreyBonusReroll(player, offer.count)
		end,
		[types.OFFER_TYPE_TEMPLE] = function(player)
			GameStore.processTempleTeleportPurchase(player)
		end,
		[types.OFFER_TYPE_HIRELING_SKILL] = function(player, offer)
			GameStore.processHirelingSkillPurchase(player, offer)
		end,
		[types.OFFER_TYPE_HIRELING_OUTFIT] = function(player, offer)
			GameStore.processHirelingOutfitPurchase(player, offer)
		end,
	}
end

-- What the store window says a player has been given.
local function summarize(player, offer)
	local types = GameStore.OfferTypes
	local counted = {
		[types.OFFER_TYPE_HOUSE] = offer.itemtype,
		[types.OFFER_TYPE_EXPBOOST] = true,
		[types.OFFER_TYPE_PREYBONUS] = true,
		[types.OFFER_TYPE_BLESSINGS] = offer.blessid,
		[types.OFFER_TYPE_ALLBLESSINGS] = true,
		[types.OFFER_TYPE_INSTANT_REWARD_ACCESS] = true,
	}
	local ids = counted[offer.type]
	for _, id in ipairs(type(ids) == "table" and ids or { ids }) do
		player:createTransactionSummary(offer.type, math.max(1, offer.count or 1), id ~= true and id or nil)
	end
end

------------------------------------------------------------------- answering

local function refuse(player, message, code)
	require("gamestore.senders").sendStoreError(player:getId(), code or GameStore.StoreErrors.STORE_ERROR_NETWORK, message)
end

local function show_coins(player)
	require("gamestore.senders").sendUpdatedStoreBalances(player:getId())
end

local function tell_bought(player, message)
	show_coins(player)
	require("gamestore.senders").sendStorePurchaseSuccessful(player:getId(), message)
end

-- Runs what gives something. Answers whether it was given and, if not, what
-- the player is told.
local function attempt(run, ...)
	local done, problem = pcall(run, ...)
	if done then
		return true
	elseif type(problem) == "table" and problem.code then
		return false, tostring(problem.message)
	end
	native.log("error", "a purchase could not be given: " .. tostring(problem))
	return false, WRONG
end

-- Charges the account and then calls `deliver`, which raises an error if the
-- product cannot be given: nothing is paid then.
local function charge(player, offer, bill, deliver)
	local id = player:getId()
	local asked = native.buy(player, {
		product = offer.name,
		description = bill.detail and ("%s (%s)"):format(offer.name, bill.detail) or offer.name,
		coins = bill.price,
		only_transferable = offer.transferableOnly == true,
		premium_days = bill.premium_days,
		name = bill.name,
		main = bill.main,
	})
	if not asked then
		return refuse(player, BUSY)
	end
	paying[id] = { offer = offer, price = bill.price, deliver = deliver }
end

local function paid(player, purchase)
	local offer = purchase.offer
	local now = { taken = false }
	delivery = now
	local given, problem = attempt(purchase.deliver, player)
	delivery = nil
	if not given then
		return now.is_told or refuse(player, problem)
	elseif not native.keep_purchase(player) then
		return
	end
	native.count_sale(offer.name)
end

-------------------------------------------------------------------- checking

-- What a product costs this player now.
local function price_of(player, offer)
	local types = GameStore.OfferTypes
	local kept = player:kv()
	if offer.type == types.OFFER_TYPE_EXPBOOST then
		local bought = tonumber(kept:get(GameStore.Kv.expBoostCount)) or 0
		return GameStore.ExpBoostValues[math.max(bought, 1)] or GameStore.getOfferPrice(offer)
	elseif offer.type == types.OFFER_TYPE_NAMECHANGE and kept:get("namelock") then
		return 0
	end
	return GameStore.getOfferPrice(offer)
end

-- Why something cannot be bought with coins, or nothing.
local function refusal(player, offer, price)
	local answer = player:canBuyOffer(offer)
	if answer.disabled == 1 then
		return answer.disabledReason ~= "" and answer.disabledReason or UNAVAILABLE
	elseif not player:canPayForOffer(price, offer.coinType, offer.transferableOnly) then
		return offer.transferableOnly and "You don't have enough transferable coins. Your purchase has been cancelled."
			or "You don't have enough coins. Your purchase has been cancelled."
	end
end

local function capitalized(name)
	return (name:lower():gsub("(%l)(%w*)", function(first, rest)
		return first:upper() .. rest
	end))
end

----------------------------------------------------- products with a question

local ask = {}

local function rename(player, offer, price, kind, answer)
	if kind ~= GameStore.ClientOfferTypes.CLIENT_STORE_OFFER_NAMECHANGE then
		return GameStore.processNameChangePurchase(player, offer, 0, "", false)
	end
	local tile = Tile(player:getPosition())
	if not tile or not tile:hasFlag(TILESTATE_PROTECTIONZONE) then
		error({ code = 1, message = "You can change name only in Protection Zone." })
	end
	local name = capitalized(answer:trim())
	if name:find("[^%a ']") then
		error({ code = 1, message = "This name contains invalid characters." })
	end
	local allowed = GameStore.canChangeToName(name)
	if not allowed.ability then
		error({ code = 1, message = allowed.reason })
	end
	charge(player, offer, { price = price, name = name }, function(buyer)
		buyer:kv():remove("namelock")
		-- ASSUMED(15.40): the words are not known.
		tell_bought(buyer, ("Your character will be called %s the next time you log in."):format(name))
	end)
end

local function hire(player, offer, price, kind, name, sex)
	if kind ~= GameStore.ClientOfferTypes.CLIENT_STORE_OFFER_HIRELING then
		return GameStore.processHirelingPurchase(player, offer, 0, "", 0, false)
	end
	local allowed = GameStore.canUseHirelingName(name)
	if not allowed.ability then
		error({ code = 1, message = allowed.reason })
	end
	charge(player, offer, { price = price, detail = capitalized(name) }, function(buyer)
		-- It says by itself that it was bought.
		GameStore.processHirelingPurchase(buyer, offer, kind, name, sex, false)
		show_coins(buyer)
	end)
end

-- Which hireling is asked first; its name comes in a message of its own.
local function rename_hireling(player, offer)
	GameStore.processHirelingChangeNamePurchase(player, offer, 0, "")
end

local function hireling_named(player, name, offer_id, hireling_id)
	local offer = GameStore.getOfferById(offer_id)
	if not offer or offer.type ~= GameStore.OfferTypes.OFFER_TYPE_HIRELING_NAMECHANGE then
		return
	end
	local price = price_of(player, offer)
	local problem = refusal(player, offer, price)
	if problem then
		return refuse(player, problem)
	end
	charge(player, offer, { price = price, detail = capitalized(name) }, function(buyer)
		local answer = GameStore.concludeHirelingNameChange(buyer, name, offer_id, hireling_id)
		if not delivery.taken then
			-- When it knows of the question, it says itself what is wrong.
			delivery.is_told = answer ~= false
			error({ code = 1, message = "Your must select a hireling." })
		end
	end)
end

local function change_hireling_sex(player, offer)
	require("gamestore.senders").sendStorePurchaseSuccessful(player:getId(), "Close the store window to select which hireling should have the sex changed.")
	player:sendHirelingSelectionModal("Choose a Hireling", "Select a hireling below", function(id, _, hireling)
		local chooser = Player(id)
		if not chooser then
			return
		end
		local price = price_of(chooser, offer)
		local problem = not hireling and "Your must select a hireling."
			or hireling.active > 0 and "Your hireling must be inside his/her lamp."
			or refusal(chooser, offer, price)
		if problem then
			return chooser:showInfoModal("Error", problem)
		end
		charge(chooser, offer, { price = price, detail = hireling.name }, function(buyer)
			if hireling.name == nil or hireling.active > 0 then
				error({ code = 1, message = "Your hireling must be inside his/her lamp." })
			end
			hireling.sex = hireling.sex == HIRELING_SEX.MALE and HIRELING_SEX.FEMALE or HIRELING_SEX.MALE
			show_coins(buyer)
		end)
	end)
end

-- Who else of the account may be its main character is asked first.
local function choose_main(player, offer, price, kind, name)
	if kind ~= GameStore.PurchaseDataTypes.MAIN_CHARACTER_CHANGE then
		if not native.look_at_siblings(player) then
			error({ code = 1, message = BUSY })
		end
		choosing[player:getId()] = offer.id
		return
	end
	local names = shown[player:getId()]
	if not names or not names[name] then
		error({ code = 1, message = "You cannot choose this character as your main character." }) -- ASSUMED(15.40)
	end
	shown[player:getId()] = nil
	charge(player, offer, { price = price, detail = name, main = name }, function(buyer)
		-- ASSUMED(15.40): the words are not known.
		tell_bought(buyer, ("%s is now your main character."):format(name))
	end)
end

local function show_siblings(player, offer, siblings)
	if not siblings then
		return refuse(player, "The main character cannot be changed on this server.")
	end
	local names = {}
	for _, sibling in ipairs(siblings) do
		names[sibling.name] = true
		local vocation = Vocation(sibling.vocation)
		sibling.vocation = vocation and vocation:getName() or ""
		sibling.world = native.world_name()
	end
	shown[player:getId()] = names
	local kind = GameStore.PurchaseDataTypes.MAIN_CHARACTER_CHANGE
	require("gamestore.senders").sendRequestPurchaseData(player:getId(), offer, kind, { characters = siblings })
end

-- What has to be settled before a character moves, in the order of the window.
local function hindrances(player)
	local skull = player:getSkull()
	return {
		skull == SKULL_RED,
		skull == SKULL_BLACK,
		player:getGuildLevel() == 3,
		player:getHouse() ~= nil,
		native.offers_coins(player:getGuid()),
	}
end

-- There is no other world to go to yet: the window tells so, along with what
-- the character would have to settle, and nothing can be paid.
local function leave_world(player, offer, _, kind)
	if kind == GameStore.PurchaseDataTypes.WORLD_TRANSFER then
		error({ code = 1, message = "This game world is not available." }) -- ASSUMED(15.40)
	end
	require("gamestore.senders").sendRequestPurchaseData(player:getId(), offer.id, GameStore.PurchaseDataTypes.WORLD_TRANSFER, {
		worlds = {},
		hindrances = hindrances(player),
	})
end

local function learn_to_ask()
	local types = GameStore.OfferTypes
	ask = {
		[types.OFFER_TYPE_NAMECHANGE] = rename,
		[types.OFFER_TYPE_HIRELING] = hire,
		[types.OFFER_TYPE_HIRELING_NAMECHANGE] = rename_hireling,
		[types.OFFER_TYPE_HIRELING_SEXCHANGE] = change_hireling_sex,
		[types.OFFER_TYPE_MAIN_CHARACTER_CHANGE] = choose_main,
		[types.OFFER_TYPE_WORLD_TRANSFER] = leave_world,
	}
end

---------------------------------------------------------------------- buying

local function buy_with_tokens(player, offer, price, deliver)
	local problem = player:getCosmeticTokenRefusal(offer, price)
	if not problem then
		local given
		given, problem = attempt(deliver, player)
		if given then
			player:setCosmeticTokens(player:getCosmeticTokens() - price)
			GameStore.insertHistory(player:getAccountId(), GameStore.HistoryTypes.HISTORY_TYPE_NONE, offer.name, -price, GameStore.CosmeticTokens.HistoryCoinType)
			native.count_sale(offer.name)
			return tell_bought(player, ("You have purchased %s for %d Cosmetic Tokens."):format(offer.name, price))
		end
	end
	refuse(player, problem)
end

local function buy(player, message)
	local offer = GameStore.getOfferById(message:getU32())
	local with_tokens, kind = message:getByte() ~= 0, message:getByte()
	if not offer then
		return refuse(player, "This offer is unavailable [1]", GameStore.StoreErrors.STORE_ERROR_INFORMATION)
	end
	if player:getVocation():getId() == 0 and not GameStore.haveOfferRook(offer.id) then
		return refuse(player, "This offer is unavailable [1]", GameStore.StoreErrors.STORE_ERROR_INFORMATION)
	elseif native.is_paying(player) then
		return refuse(player, BUSY)
	end
	local price = price_of(player, offer)
	-- A sale ended while its page was open: the new price is shown first.
	if GameStore.isAboveShownPrice(player, offer, price) then
		refuse(player, GameStore.SALE_ENDED_MESSAGE)
		return GameStore.resendPage(player, offer.id)
	end
	local question, deliver = ask[offer.type], give[offer.type]
	if with_tokens then
		if not deliver then
			return refuse(player, "This product cannot be bought with Cosmetic Tokens.")
		end
		return buy_with_tokens(player, offer, price, function(buyer)
			deliver(buyer, offer)
		end)
	end
	local problem = refusal(player, offer, price)
	if problem then
		return refuse(player, problem)
	elseif not question and not deliver then
		return refuse(player, "This offer is unavailable [2]", GameStore.StoreErrors.STORE_ERROR_INFORMATION)
	elseif question then
		local name = kind >= 1 and kind <= 4 and message:getString() or ""
		local sex = kind == 3 and message:getByte() or 0
		local asked, reason = attempt(question, player, offer, price, kind, name, sex)
		return asked or refuse(player, reason)
	end
	local days = offer.type == GameStore.OfferTypes.OFFER_TYPE_PREMIUM and offer.id - 3000 or nil
	charge(player, offer, { price = price, premium_days = days }, function(buyer)
		-- It may have been got elsewhere meanwhile: a bundle is given whole or
		-- not at all. Premium was given along with the payment.
		local now = days and {} or buyer:canBuyOffer(offer)
		if now.disabled == 1 then
			error({ code = 1, message = now.disabledReason ~= "" and now.disabledReason or UNAVAILABLE })
		end
		deliver(buyer, offer)
		for _, product in ipairs(offer.type == GameStore.OfferTypes.OFFER_TYPE_BUNDLE and offer.products or { { offer = offer } }) do
			summarize(buyer, product.offer)
		end
		tell_bought(buyer, ("You have purchased %s for %d coins."):format(offer.name, price))
	end)
end

----------------------------------------------------------- gifts and history

local function give_coins(player, message)
	local to, coins = message:getString(), message:getU32()
	local code = GameStore.StoreErrors.STORE_ERROR_TRANSFER
	if coins == 0 or player:getTransferableCoins() < coins then
		return refuse(player, "You don't have this amount of coins.", code)
	elseif to:lower() == player:getName():lower() then
		return refuse(player, "You can't transfer coins to yourself.", code)
	elseif not native.give_coins(player, to, coins) then
		return refuse(player, BUSY, code)
	end
	giving[player:getId()] = { to = to, coins = coins }
end

local function gave(player, gift, kind)
	local problems = {
		too_few = "You don't have this amount of coins.",
		nobody = "We couldn't find that player.",
		oneself = "You cannot transfer coin to a character in the same account.",
	}
	if kind ~= "given" then
		return refuse(player, problems[kind] or WRONG, GameStore.StoreErrors.STORE_ERROR_TRANSFER)
	end
	tell_bought(player, ("You have transfered %d coins to %s successfully"):format(gift.coins, gift.to))
end

local function read_history(player, number, lines)
	lines = math.min(lines > 0 and lines or REGULAR_LINES, MOST_LINES)
	if native.read_purchases(player, number, lines) then
		reading[player:getId()] = { number = number, lines = lines }
	end
end

local function show_history(player, asked, lines, total)
	page = { lines = lines, total = total }
	require("gamestore.senders").sendStoreTransactionHistory(player:getId(), asked.number + 1, asked.lines)
	page = nil
end

local function no_details(player)
	refuse(player, "No transaction details available for this transaction.", GameStore.StoreErrors.STORE_ERROR_HISTORY)
end

-- Coins of the market, in the two forms the client knows: a single trade, or
-- an offer that was sold little by little.
local function show_details(player, line, found)
	if not found then
		return no_details(player)
	end
	local shown = { character = found.character, piecePrice = found.price }
	if found.left then
		local sold, parts = 0, {}
		for index, trade in ipairs(found.trades) do
			sold = sold - trade.coins
			parts[index] = {
				time = trade.time,
				description = ("%d Tibia Coins sold"):format(-trade.coins), -- ASSUMED(15.40)
				currency = GameStore.TransactionCurrency.GOLD,
				balance = -trade.coins * found.price,
			}
		end
		shown.soldCoins, shown.parts = sold, parts
		shown.totalCoins, shown.coinsInMarket = sold + found.left, found.standing
		shown.receivedGold = sold * found.price
	else
		local trade = found.trades[1]
		shown.time, shown.description = trade.time, trade.words
		shown.coins, shown.gold = trade.coins, -trade.coins * found.price
	end
	require("gamestore.senders").sendTransactionDetails(player:getId(), line, shown)
end

------------------------------------------------------------------ what comes

function kinetix.hooks.store(who, kind, lines, total)
	local player = classes.old(who)
	local id = player:getId()
	if kind == "coins" then
		return show_coins(player)
	elseif kind == "page" then
		local asked = reading[id]
		reading[id] = nil
		return asked and show_history(player, asked, lines, total)
	elseif kind == "siblings" then
		local offer = choosing[id]
		choosing[id] = nil
		return offer and show_siblings(player, offer, lines)
	elseif kind == "details" then
		return show_details(player, total, lines and lines[1])
	end
	local gift, purchase = giving[id], paying[id]
	giving[id], paying[id] = nil, nil
	if gift then
		return gave(player, gift, kind)
	elseif not purchase then
		return
	elseif kind == "paid" then
		return paid(player, purchase)
	end
	show_coins(player)
	refuse(player, kind == "too_few" and "You don't have enough coins. Your purchase has been cancelled."
		or kind == "name_taken" and "This name is already used, please try again!"
		or WRONG)
end

kinetix.listen("logout", function(who)
	local id = native.creature(who, "number")
	paying[id], giving[id], reading[id], choosing[id], shown[id] = nil, nil, nil, nil, nil
end, function() end)

local answers = {
	[BUY] = buy,
	[TRANSFER] = give_coins,
	[HISTORY] = function(player, message)
		read_history(player, 0, message:getByte())
	end,
	[PAGE] = function(player, message)
		local number = message:getU32()
		read_history(player, number, message:getByte())
	end,
	[DETAILS] = function(player, message)
		-- Its window waits for an answer.
		if not native.examine_purchase(player, message:getU32()) then
			no_details(player)
		end
	end,
	[HIRELING_NAME] = function(player, message)
		local name = message:getString()
		local offer = message:getU32()
		hireling_named(player, name, offer, message:getU32())
	end,
}

function purchases.open()
	learn_to_give()
	learn_to_ask()

	-- What scripts of Canary call to be paid, while something is being given.
	-- The account was charged before.
	function Player:makeCoinTransaction()
		if not delivery then
			error("coins are only taken by buying in the store", 2)
		end
		delivery.taken = true
		return true
	end
	classes.own(Player.makeCoinTransaction)

	function GameStore.insertHistory(account, mode, description, amount, currency)
		for _, player in ipairs(Game.getPlayers()) do
			if player:getAccountId() == account then
				return native.note_purchase(player, mode, currency, amount, description)
			end
		end
		return false
	end
	function GameStore.retrieveHistoryTotalPages()
		return page and page.total or 0
	end
	function GameStore.retrieveHistoryEntries()
		return page and page.lines or {}
	end
	function GameStore.getPopularityScore(name)
		return math.min(native.sales(name), 0xFFFF)
	end
	for _, name in ipairs({ "insertHistory", "retrieveHistoryTotalPages", "retrieveHistoryEntries", "getPopularityScore" }) do
		classes.own(GameStore[name])
	end

	local parsers = require("gamestore.parsers")
	local receive = parsers.onRecvbyte
	function parsers.onRecvbyte(player, message, byte)
		if byte == OPEN then
			-- The website may have added some.
			native.look_at_coins(player)
		end
		local answer = answers[byte]
		if not answer then
			return receive(player, message, byte)
		elseif player:getVocation():getId() == 0 and not GameStore.haveCategoryRook() then
			player:sendCancelMessage("Store don't have offers for rookgaard citizen.")
			return false
		elseif byte ~= HIRELING_NAME and byte ~= DETAILS then
			if player:isUIExhausted(250) then
				if byte == BUY or byte == TRANSFER then
					-- Its window waits for an answer.
					refuse(player, BUSY)
				else
					player:sendCancelMessage("You are exhausted.")
				end
				return true
			end
			player:updateUIExhausted()
		end
		answer(player, message)
		return true
	end
	classes.own(parsers.onRecvbyte)
end

return purchases
