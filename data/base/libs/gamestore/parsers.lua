local helpers = require("gamestore.helpers")
local senders = require("gamestore.senders")
local parsing = {}

local useOfferConfigure = helpers.useOfferConfigure
local isPaidOnAnswer = helpers.isPaidOnAnswer
local isAskingForDialog = helpers.isAskingForDialog
local sendOfferDescription = senders.sendOfferDescription
local sendTransactionDetails = senders.sendTransactionDetails
local openStore = senders.openStore
local sendShowStoreOffers = senders.sendShowStoreOffers
local sendShowStoreOffersOnOldProtocol = senders.sendShowStoreOffersOnOldProtocol
local sendStoreError = senders.sendStoreError
local sendStorePurchaseSuccessful = senders.sendStorePurchaseSuccessful
local sendUpdatedStoreBalances = senders.sendUpdatedStoreBalances
local sendStoreTransactionHistory = senders.sendStoreTransactionHistory
local sendHomePage = senders.sendHomePage

local function isItsPacket(byte)
	for k, v in pairs(GameStore.RecivedPackets) do
		if v == byte then
			return true
		end
	end
	return false
end

local function fuzzySearchOffer(searchString)
	local results = {}
	for i, category in ipairs(GameStore.Categories) do
		if category.offers then
			for j, offer in ipairs(category.offers) do
				-- plain text: characters such as ( [ % are not a Lua pattern
				if string.find(offer.name:lower(), searchString:lower(), 1, true) then
					table.insert(results, offer)
				end
			end
		end
	end
	return results
end

local function queueSendStoreAlertToUser(message, delay, playerId, storeErrorCode)
	storeErrorCode = storeErrorCode and storeErrorCode or GameStore.StoreErrors.STORE_ERROR_NETWORK
	addPlayerEvent(sendStoreError, delay, playerId, storeErrorCode, message)
end

-- 0xE8 GETOFFERDESCRIPTION, 15.40 (client.exe 140684d70): u32 offer. Answered with 0xEA (u32 offer, string16).
local function parseGetOfferDescription(playerId, msg)
	local offerId = msg:getU32()
	local player = Player(playerId)
	if not player then
		return
	end

	local offer = GameStore.getOfferById(offerId)
	if not offer then
		return
	end
	local description = offer.description
	if not description or description == "" then
		description = GameStore.getDefaultDescription(offer.type, offer.count)
	end
	sendOfferDescription(player, offerId, description or "")
end

-- 0xE9 STOREEVENT, 15.40 (client.exe 140686700): u8 event, then the value of GameStore.StoreEvents. The official
-- server only counts them; nothing is kept here.
local function parseStoreEvent(playerId, msg)
	local events = GameStore.StoreEvents
	local eventType = msg:getByte()
	if eventType == events.OFFER_VIEWED or eventType == events.OPEN_TIME then
		msg:getU32()
	elseif eventType == events.TEXT then
		msg:getString()
	elseif eventType == events.SORT_ORDER then
		msg:getByte()
	end
end

-- 0xEC SETHIRELINGNAME, 15.40 (client.exe 140685820): string16 name, u32, u32 (the two u32 of the 0xDB)
local function parseSetHirelingName(playerId, msg)
	local name = msg:getString()
	local offerId = msg:getU32()
	local hirelingId = msg:getU32()
	local player = Player(playerId)
	if player then
		GameStore.concludeHirelingNameChange(player, name, offerId, hirelingId)
	end
end

-- 0xC9 GETTRANSACTIONDETAILS, 15.40 (client.exe 140684d70): u32 transaction (the id sent in 0xFD).
-- Answered with 0xCB. Only coins sold or bought on the Market have details (store_history_market).
-- A sell offer that was sold little by little is answered with all its sales (form 1), the others with the single one.
-- ASSUMED(15.40): every sale keeps its own row in the history, and all of them open the same details
local function offerInParts(accountId, offerId, offerCreated)
	if offerId == 0 then
		return nil
	end
	local resultId = db.storeQuery(string.format("SELECT h.`time`, h.`description`, m.`character_name`, m.`coins`, m.`piece_price`, m.`total_price`, m.`offer_left` FROM `store_history` h INNER JOIN `store_history_market` m ON m.`history_id` = h.`id` WHERE h.`account_id` = %d AND m.`offer_id` = %d AND m.`offer_created` = %d ORDER BY h.`id`", accountId, offerId, offerCreated))
	if not resultId then
		return nil
	end

	local details = { soldCoins = 0, receivedGold = 0, coinsInMarket = 0, parts = {} }
	local left = 0
	repeat
		local coins, gold = Result.getNumber(resultId, "coins"), Result.getNumber(resultId, "total_price")
		details.character = Result.getString(resultId, "character_name")
		details.piecePrice = Result.getNumber(resultId, "piece_price")
		details.soldCoins = details.soldCoins + coins
		details.receivedGold = details.receivedGold + gold
		left = Result.getNumber(resultId, "offer_left")
		-- ASSUMED(15.40): one line for each sale, with the gold it brought
		table.insert(details.parts, {
			time = Result.getNumber(resultId, "time"),
			description = string.format("%d Tibia Coins sold", coins),
			currency = GameStore.TransactionCurrency.GOLD,
			balance = gold,
		})
	until not Result.next(resultId)
	Result.free(resultId)

	if #details.parts == 1 and left == 0 then
		return nil
	end
	details.totalCoins = details.soldCoins + left

	-- a cancelled or expired offer left the Market: its coins went back to the account
	resultId = db.storeQuery(string.format("SELECT `amount` FROM `market_offers` WHERE `id` = %d AND `created` = %d", offerId, offerCreated))
	if resultId then
		details.coinsInMarket = Result.getNumber(resultId, "amount")
		Result.free(resultId)
	end
	return details
end

local function parseGetTransactionDetails(playerId, msg)
	local transactionId = msg:getU32()
	local player = Player(playerId)
	if not player then
		return
	end

	local resultId = db.storeQuery("SELECT h.`time`, h.`description`, h.`coin_amount`, m.`character_name`, m.`coins`, m.`piece_price`, m.`total_price`, m.`offer_id`, m.`offer_created` FROM `store_history` h INNER JOIN `store_history_market` m ON m.`history_id` = h.`id` WHERE h.`id` = " .. transactionId .. " AND h.`account_id` = " .. player:getAccountId())
	if not resultId then
		return addPlayerEvent(sendStoreError, 250, playerId, GameStore.StoreErrors.STORE_ERROR_HISTORY, "No transaction details available for this transaction.")
	end

	local sold = Result.getNumber(resultId, "coin_amount") < 0
	local coins = Result.getNumber(resultId, "coins")
	local totalPrice = Result.getNumber(resultId, "total_price")
	local details = {
		time = Result.getNumber(resultId, "time"),
		description = Result.getString(resultId, "description"),
		character = Result.getString(resultId, "character_name"),
		coins = sold and -coins or coins,
		piecePrice = Result.getNumber(resultId, "piece_price"),
		gold = sold and totalPrice or -totalPrice,
	}
	local offerId, offerCreated = Result.getNumber(resultId, "offer_id"), Result.getNumber(resultId, "offer_created")
	Result.free(resultId)
	sendTransactionDetails(playerId, transactionId, offerInParts(player:getAccountId(), offerId, offerCreated) or details)
end

-- 0xFB ends with the sort order (0 no change, 1 popularity, 2 name, 3 newest) and GameStore.DeepLinkSource
local function parseRequestStoreOffersTail(oldProtocol, msg)
	if oldProtocol then
		return 0
	end

	local sortOrder = msg:getByte()
	msg:getByte()
	return sortOrder
end

local function onRecvbyte(player, msg, byte)
	if player:getVocation():getId() == 0 and not GameStore.haveCategoryRook() then
		player:sendCancelMessage("Store don't have offers for rookgaard citizen.")
		return false
	end

	-- the answers of a Store dialog (0xC9 transaction details, 0xE9 dialog event, 0xEC hireling name) are not
	-- throttled: the client waits for the answer, and a dropped one would leave its window open
	local isDialogAnswer = byte == GameStore.RecivedPackets.C_GetTransactionDetails or byte == GameStore.RecivedPackets.C_StoreEvent or byte == GameStore.RecivedPackets.C_ParseHirelingName
	if not isDialogAnswer and player:isUIExhausted(250) then
		player:sendCancelMessage("You are exhausted.")
		return true
	end

	local playerId = player:getId()

	if byte == GameStore.RecivedPackets.C_GetOfferDescription then
		parseGetOfferDescription(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_GetTransactionDetails then
		parseGetTransactionDetails(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_ParseHirelingName then
		parseSetHirelingName(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_StoreEvent then
		parseStoreEvent(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_TransferCoins then
		parseTransferableCoins(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_OpenStore then
		parseOpenStore(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_RequestStoreOffers then
		parseRequestStoreOffers(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_BuyStoreOffer then
		parseBuyStoreOffer(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_OpenTransactionHistory then
		parseOpenTransactionHistory(playerId, msg)
	elseif byte == GameStore.RecivedPackets.C_RequestTransactionHistory then
		parseRequestTransactionHistory(playerId, msg)
	end

	return true
end

local function parseTransferableCoins(playerId, msg)
	local player = Player(playerId)
	if not player then
		return false
	end

	local reciver = msg:getString()
	local amount = msg:getU32()

	if player:getTransferableCoins() < amount then
		return addPlayerEvent(sendStoreError, 350, playerId, GameStore.StoreErrors.STORE_ERROR_TRANSFER, "You don't have this amount of coins.")
	end

	if reciver:lower() == player:getName():lower() then
		return addPlayerEvent(sendStoreError, 350, playerId, GameStore.StoreErrors.STORE_ERROR_TRANSFER, "You can't transfer coins to yourself.")
	end

	local resultId = db.storeQuery("SELECT `account_id` FROM `players` WHERE `name` = " .. db.escapeString(reciver:lower()) .. "")
	if not resultId then
		return addPlayerEvent(sendStoreError, 350, playerId, GameStore.StoreErrors.STORE_ERROR_TRANSFER, "We couldn't find that player.")
	end

	local accountId = Result.getNumber(resultId, "account_id")
	if accountId == player:getAccountId() then
		return addPlayerEvent(sendStoreError, 350, playerId, GameStore.StoreErrors.STORE_ERROR_TRANSFER, "You cannot transfer coin to a character in the same account.")
	end

	db.query("UPDATE `accounts` SET `coins_transferable` = `coins_transferable` + " .. amount .. " WHERE `id` = " .. accountId)
	player:removeTransferableCoinsBalance(amount)
	addPlayerEvent(sendStorePurchaseSuccessful, 550, playerId, "You have transfered " .. amount .. " coins to " .. reciver .. " successfully")

	-- Adding history for both receiver/sender
	GameStore.insertHistory(accountId, GameStore.HistoryTypes.HISTORY_TYPE_NONE, player:getName() .. " transferred you this amount.", amount, GameStore.CoinType.Transferable)
	GameStore.insertHistory(player:getAccountId(), GameStore.HistoryTypes.HISTORY_TYPE_NONE, "You transferred this amount to " .. reciver, -1 * amount, GameStore.CoinType.Transferable)
	openStore(playerId)
	player:updateUIExhausted()
end

local function parseOpenStore(playerId, msg)
	openStore(playerId)

	local category = GameStore.Categories and GameStore.Categories[1] or nil
	if category then
		addPlayerEvent(sendShowStoreOffers, 50, playerId, category)
	end
end

local function parseRequestStoreOffers(playerId, msg)
	local player = Player(playerId)
	if not player then
		return false
	end

	local actionType = msg:getByte()
	local oldProtocol = player:getClient().version < 1200

	if oldProtocol then
		local stringParam = msg:getString()
		local category = GameStore.getCategoryByName(stringParam)
		if category then
			addPlayerEvent(sendShowStoreOffersOnOldProtocol, 350, playerId, category)
		end
	elseif actionType == GameStore.ActionType.OPEN_CATEGORY then
		local stringParam = msg:getString()
		local filter = player:getClient().version >= 1525 and msg:getString() or ""
		local category = GameStore.getCategoryByName(stringParam)
		if category then
			addPlayerEvent(sendShowStoreOffers, 50, playerId, category, nil, parseRequestStoreOffersTail(oldProtocol, msg), filter)
			player:updateUIExhausted()
			return
		end
	elseif actionType == GameStore.ActionType.OPEN_HOME then
		sendHomePage(player:getId())
		if category then
			addPlayerEvent(sendShowStoreOffers, 50, playerId, "Home Offers")
		end
	elseif actionType == GameStore.ActionType.OPEN_CATEGORY_LINK then
		local link = msg:getByte()
		local categoryName = GameStore.CategoryLinks[link]
		if link == 0 and configManager.getBoolean(configKeys.VIP_SYSTEM_ENABLED) then
			categoryName = "VIP Shop"
		end

		local category = categoryName and GameStore.getCategoryByName(categoryName)
		if category then
			addPlayerEvent(sendShowStoreOffers, 50, playerId, category)
		end
	elseif actionType == GameStore.ActionType.OPEN_OFFER_LINK then
		local offerId = GameStore.OfferLinks[msg:getByte()]
		local category = offerId and GameStore.getCategoryByOffer(offerId)
		if category then
			addPlayerEvent(sendShowStoreOffers, 50, playerId, category, offerId)
		end
	elseif actionType == GameStore.ActionType.OPEN_OFFER then
		local offerId = msg:getU32()
		if offerId > GameStore.OUTFIT_OFFER_ID_BASE then
			offerId = GameStore.getOfferIdByOutfitLookType(offerId - GameStore.OUTFIT_OFFER_ID_BASE) or 0
		end
		local category = GameStore.getCategoryByOffer(offerId)
		if category then
			addPlayerEvent(sendShowStoreOffers, 50, playerId, category, offerId)
		end
	elseif actionType == GameStore.ActionType.OPEN_SEARCH then
		local searchString = msg:getString()
		local results = GameStore.fuzzySearchOffer(searchString)
		if not results or #results == 0 then
			parseRequestStoreOffersTail(oldProtocol, msg)
			return addPlayerEvent(sendStoreError, 250, playerId, GameStore.StoreErrors.STORE_ERROR_INFORMATION, 'No results found for "' .. searchString .. '".')
		end

		local searchResultsCategory = {
			name = "Search",
			offers = results,
		}

		addPlayerEvent(sendShowStoreOffers, 250, playerId, searchResultsCategory)
	end
	parseRequestStoreOffersTail(oldProtocol, msg)
	player:updateUIExhausted()
end

-- Used on cyclopedia store summary
local function insertPlayerTransactionSummary(player, offer)
	local id = offer.id
	if offer.type == GameStore.OfferTypes.OFFER_TYPE_HOUSE then
		id = offer.itemtype
	elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_BLESSINGS then
		id = offer.blessid
	end
	player:createTransactionSummary(offer.type, math.max(1, offer.count or 1), id)
end

local function parseBuyStoreOffer(playerId, msg)
	local player = Player(playerId)
	local id = msg:getU32()
	local offer = GameStore.getOfferById(id)
	-- 15.40 (client.exe): u32 offer, bool pay with Cosmetic Tokens, u8 type (GameStore.PurchaseDataTypes; 0 plain)
	local payWithTokens = player:getClient().version >= 1540 and msg:getByte() ~= 0
	local productType = msg:getByte()
	local configuredString
	local configuredByte
	if not offer then
		return false
	end

	-- Cooldown Purchase
	local playerKV = player:kv()
	local purchaseCooldown = playerKV:get(GameStore.Kv.purchaseCooldown) or 0
	local currentTime = os.time()
	local waittime = purchaseCooldown - currentTime
	if waittime > 0 then
		queueSendStoreAlertToUser("You are making many purchases simultaneously in a few moments.", 250, playerId)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You are making many purchases simultaneously in a few moments.")
		return false
	end
	-- the first packet of an offer with a dialog buys nothing: the answer comes right after it
	if not isAskingForDialog(offer.type, productType) then
		playerKV:set(GameStore.Kv.purchaseCooldown, os.time() + 5)
	end

	-- All guarding conditions under which the offer should not be processed must be included here
	if
		not table.contains(GameStore.OfferTypes, offer.type) -- we've got an invalid offer type
		or not player
		or (player:getVocation():getId() == 0) and (not GameStore.haveOfferRook(id)) -- we don't have such offer
		or not offer
		or (offer.type == GameStore.OfferTypes.OFFER_TYPE_NONE) -- offer is disabled
		or (
			offer.type ~= GameStore.OfferTypes.OFFER_TYPE_NAMECHANGE
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_EXPBOOST
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_PREYBONUS
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_PREYSLOT
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_WEEKLY_TASK_EXPANSION
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_TEMPLE
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_SEXCHANGE
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_INSTANT_REWARD_ACCESS
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_HIRELING
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_HIRELING_NAMECHANGE
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_HIRELING_SEXCHANGE
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_HIRELING_SKILL
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_HIRELING_OUTFIT
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_WORLD_TRANSFER
			and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_MAIN_CHARACTER_CHANGE
			and not offer.id
		)
	then
		return queueSendStoreAlertToUser("This offer is unavailable [1]", 350, playerId, GameStore.StoreErrors.STORE_ERROR_INFORMATION)
	end

	-- At this point the purchase is assumed to be formatted correctly
	local purchaseExpCount = playerKV:get(GameStore.Kv.expBoostCount) or 0
	local offerPrice = offer.type == GameStore.OfferTypes.OFFER_TYPE_EXPBOOST and GameStore.ExpBoostValues[purchaseExpCount] or GameStore.getOfferPrice(offer)
	local offerCoinType = offer.coinType
	if offer.type == GameStore.OfferTypes.OFFER_TYPE_NAMECHANGE and player:kv():get("namelock") then
		offerPrice = 0
	end
	-- the sale ended while its page was open: nothing is charged and the page is sent again with the new price
	if GameStore.isAboveShownPrice(player, offer, offerPrice) then
		queueSendStoreAlertToUser(GameStore.SALE_ENDED_MESSAGE, 250, playerId)
		return addPlayerEvent(GameStore.resendPage, 300, playerId, offer.id)
	end

	-- Check if offer can be honored
	if payWithTokens then
		local refusal = player:getCosmeticTokenRefusal(offer, offerPrice)
		if refusal then
			return queueSendStoreAlertToUser(refusal, 250, playerId)
		end
	else
		-- the buttons of the client are only a hint: the restrictions of the offer are checked again here
		local canBuy = player:canBuyOffer(offer)
		if canBuy.disabled == 1 then
			return queueSendStoreAlertToUser(canBuy.disabledReason ~= "" and canBuy.disabledReason or "This product is not available for this character.", 250, playerId)
		end
		if offerPrice > 0 and not player:canPayForOffer(offerPrice, offerCoinType, offer.transferableOnly) then
			local message = offer.transferableOnly and "You don't have enough transferable coins. Your purchase has been cancelled." or "You don't have enough coins. Your purchase has been cancelled."
			return queueSendStoreAlertToUser(message, 250, playerId)
		end
	end

	-- Use pcall to catch unhandled errors and send an alert to the user because the client expects it at all times; (OTClient will unlock UI)
	-- Handled errors are thrown to indicate that the purchase has failed;
	-- Handled errors have a code index and unhandled errors do not
	local pcallOk, pcallError = pcall(function()
		if productType == 1 or productType == 2 or productType == 4 then
			configuredString = msg:getString()
		elseif productType == 3 then
			configuredString = msg:getString()
			configuredByte = msg:getByte()
		end

		if offer.type == GameStore.OfferTypes.OFFER_TYPE_ITEM or offer.type == GameStore.OfferTypes.OFFER_TYPE_ITEM_UNIQUE then
			GameStore.processItemPurchase(player, offer.itemtype, offer.count or 1, offer.movable, offer.setOwner)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_INSTANT_REWARD_ACCESS then
			GameStore.processInstantRewardAccess(player, offer.count)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_CHARMS then
			GameStore.processCharmsPurchase(player)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_BLESSINGS then
			GameStore.processSingleBlessingPurchase(player, offer.blessid, offer.count)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_ALLBLESSINGS then
			GameStore.processAllBlessingsPurchase(player, offer.count)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_DEATH_REDEMPTION then
			GameStore.processDeathRedemptionPurchase(player)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_PREMIUM then
			GameStore.processPremiumPurchase(player, offer.id)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_STACKABLE then
			GameStore.processStackablePurchase(player, offer.itemtype, offer.count, offer.name, offer.movable, offer.setOwner)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_HOUSE or offer.type == GameStore.OfferTypes.OFFER_TYPE_ITEM_BED then
			GameStore.processHouseRelatedPurchase(player, offer)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_OUTFIT or offer.type == GameStore.OfferTypes.OFFER_TYPE_OUTFIT_ADDON then
			GameStore.processOutfitPurchase(player, offer.sexId, offer.addon)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_MOUNT then
			GameStore.processMountPurchase(player, offer.id)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_BUNDLE then
			GameStore.processBundlePurchase(player, offer)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_NAMECHANGE then
			local newName = configuredString or ""
			GameStore.processNameChangePurchase(player, offer, productType, newName, payWithTokens)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_SEXCHANGE then
			GameStore.processSexChangePurchase(player)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_EXPBOOST then
			GameStore.processExpBoostPurchase(player)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_WEEKLY_TASK_EXPANSION then
			GameStore.processWeeklyTaskExpansion(player)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_PREYSLOT then
			GameStore.processPreyThirdSlot(player)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_PREYBONUS then
			GameStore.processPreyBonusReroll(player, offer.count)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_TEMPLE then
			GameStore.processTempleTeleportPurchase(player)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_CHARGES then
			GameStore.processChargesPurchase(player, offer.itemtype, offer.name, offer.charges, offer.movable, offer.setOwner)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_HIRELING then
			local hirelingName = configuredString or ""
			local sex = configuredByte or 0
			GameStore.processHirelingPurchase(player, offer, productType, hirelingName, sex, payWithTokens)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_HIRELING_NAMECHANGE then
			local hirelingName = configuredString or ""
			GameStore.processHirelingChangeNamePurchase(player, offer, productType, hirelingName)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_HIRELING_SEXCHANGE then
			GameStore.processHirelingChangeSexPurchase(player, offer)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_HIRELING_SKILL then
			GameStore.processHirelingSkillPurchase(player, offer)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_HIRELING_OUTFIT then
			GameStore.processHirelingOutfitPurchase(player, offer)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_WORLD_TRANSFER then
			GameStore.processWorldTransferPurchase(player, offer, productType, configuredString, payWithTokens)
		elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_MAIN_CHARACTER_CHANGE then
			GameStore.processMainCharacterChangePurchase(player, offer, productType, configuredString, payWithTokens)
		else
			-- This should never happen by our convention, but just in case the guarding condition is messed up...
			error({ code = 0, message = "This offer is unavailable [2]" })
		end
	end)

	if not pcallOk then
		local alertMessage = pcallError.code and pcallError.message or "Something went wrong. Your purchase has been cancelled."

		-- unhandled error
		if not pcallError.code then
			logger.warn("[parseBuyStoreOffer] - Purchase failed due to an unhandled script error. Stacktrace: {}", pcallError)
		end

		return queueSendStoreAlertToUser(alertMessage, 500, playerId)
	end

	local summaryTypes = { GameStore.OfferTypes.OFFER_TYPE_HOUSE, GameStore.OfferTypes.OFFER_TYPE_EXPBOOST, GameStore.OfferTypes.OFFER_TYPE_PREYBONUS, GameStore.OfferTypes.OFFER_TYPE_BLESSINGS, GameStore.OfferTypes.OFFER_TYPE_ALLBLESSINGS, GameStore.OfferTypes.OFFER_TYPE_INSTANT_REWARD_ACCESS }
	local delivered = { { offer = offer } }
	if offer.type == GameStore.OfferTypes.OFFER_TYPE_BUNDLE then
		delivered = offer.products
	end
	for _, product in ipairs(delivered) do
		if table.contains(summaryTypes, product.offer.type) then
			insertPlayerTransactionSummary(player, product.offer)
		end
	end
	local configure = useOfferConfigure(offer.type)
	if configure ~= GameStore.ConfigureOffers.SHOW_CONFIGURE and not isPaidOnAnswer(offer.type) then
		local paid
		if payWithTokens then
			paid = player:makeCosmeticTokenTransaction(offer, offerPrice)
		else
			paid = player:makeCoinTransaction(offer)
		end
		if not paid then
			return player:showInfoModal("Error", "Purchase transaction error")
		end

		local message = string.format("You have purchased %s for %d %s.", offer.name, offerPrice, payWithTokens and "Cosmetic Tokens" or "coins")
		sendUpdatedStoreBalances(playerId)
		return addPlayerEvent(sendStorePurchaseSuccessful, 650, playerId, message)
	end

	player:updateUIExhausted()
	return true
end

-- Both functions use same formula!
local function parseOpenTransactionHistory(playerId, msg)
	local player = Player(playerId)
	if not player then
		return
	end

	local page = 1
	local entriesPerPage = msg:getByte()
	sendStoreTransactionHistory(playerId, page, entriesPerPage)
	player:updateUIExhausted()
end

local function parseRequestTransactionHistory(playerId, msg)
	local player = Player(playerId)
	if not player then
		return
	end

	local page = msg:getU32()
	local entriesPerPage = msg:getByte()
	sendStoreTransactionHistory(playerId, page + 1, entriesPerPage)
	player:updateUIExhausted()
end

parsing.isItsPacket = isItsPacket
parsing.fuzzySearchOffer = fuzzySearchOffer
parsing.onRecvbyte = onRecvbyte
parsing.parseGetOfferDescription = parseGetOfferDescription
parsing.parseStoreEvent = parseStoreEvent
parsing.parseSetHirelingName = parseSetHirelingName
parsing.parseGetTransactionDetails = parseGetTransactionDetails
parsing.parseTransferableCoins = parseTransferableCoins
parsing.parseOpenStore = parseOpenStore
parsing.parseRequestStoreOffers = parseRequestStoreOffers
parsing.parseBuyStoreOffer = parseBuyStoreOffer
parsing.parseOpenTransactionHistory = parseOpenTransactionHistory
parsing.parseRequestTransactionHistory = parseRequestTransactionHistory

return parsing
