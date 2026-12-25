local helpers = require("gamestore.helpers")
local senders = {}

local convertType = helpers.convertType
local useOfferConfigure = helpers.useOfferConfigure

local function getCategoriesRook()
	local tmpTable, count = {}, 0
	for i, v in pairs(GameStore.Categories) do
		if v.rookgaard then
			tmpTable[#tmpTable + 1] = v
			count = count + 1
		end
	end

	return tmpTable, count
end

--==Sending==--
-- tells OTClient which offers of the page that follows can be paid with Cosmetic Tokens
local function sendCosmeticTokenOffers(player, offers)
	-- 15.40: each sub-offer carries the flag, no side channel
	if player:getClient().version >= 1540 then
		return
	end
	local ids = {}
	for _, offer in ipairs(offers or {}) do
		if offer.cosmeticTokens then
			ids[#ids + 1] = offer.id
		end
	end
	player:sendExtendedOpcode(GameStore.CosmeticTokens.Opcode, table.concat(ids, ","))
end

local function openStore(playerId)
	local player = Player(playerId)
	if not player then
		return false
	end

	if not GameStore.Categories then
		return false
	end

	local oldProtocol = player:getClient().version < 1200
	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_OpenStore)
	if oldProtocol then
		msg:addByte(0x00)
	end

	local GameStoreCount
	local GameStoreCategories
	if player:getVocation():getId() == 0 then
		GameStoreCategories, GameStoreCount = getCategoriesRook()
	else
		GameStoreCategories, GameStoreCount = GameStore.Categories, #GameStore.Categories
	end
	local addCategory = function(category)
		msg:addString(category.name, "openStore - category.name")
		if oldProtocol then
			msg:addString(category.description, "openStore - category.description")
		end

		msg:addByte(category.state or GameStore.States.STATE_NONE)
		local size = #category.icons > 255 and 255 or #category.icons
		msg:addByte(size)
		for _, icon in ipairs(category.icons) do
			if size > 0 then
				msg:addString(icon, "openStore - icon")
				size = size - 1
			end
		end

		if category.parent then
			msg:addString(category.parent, "openStore - category.parent")
		else
			msg:addU16(0)
		end
	end

	if GameStoreCategories then
		msg:addU16(GameStoreCount)
		for _, category in ipairs(GameStoreCategories) do
			addCategory(category)
		end
		msg:sendToPlayer(player)
		sendStoreBalanceUpdating(playerId, true)
		if player.getCosmeticTokens and player:isUsingOtClient() then
			player:setCosmeticTokens(player:getCosmeticTokens()) -- resends the balance
		end
	end
end

local function sendOfferDescription(player, offerId, description)
	local msg = NetworkMessage()
	msg:addByte(0xEA)
	msg:addU32(offerId)
	msg:addString(description, "sendOfferDescription - description")
	msg:sendToPlayer(player)
end

-- Visual of an offer (15.40, client.exe 140657e70): u8 type, then the data of the type. A bundle shows its first
-- product. Returns 1 when the client can try the product on.
local function addVisual(msg, player, offer)
	if offer.type == GameStore.OfferTypes.OFFER_TYPE_BUNDLE then
		offer = offer.products[1].offer
	end

	local type = convertType(offer.type)
	msg:addByte(type)
	if type == GameStore.ConverType.SHOW_NONE then
		msg:addString(offer.icons[1], "addVisual - offer.icons[1]")
	elseif type == GameStore.ConverType.SHOW_MOUNT then
		local mount = Mount(offer.id)
		msg:addU16(mount and mount:getClientId() or 0)
		return 1
	elseif type == GameStore.ConverType.SHOW_ITEM then
		msg:addU16(offer.itemtype)
	elseif type == GameStore.ConverType.SHOW_OUTFIT or type == GameStore.ConverType.SHOW_HIRELING then
		if type == GameStore.ConverType.SHOW_HIRELING then
			msg:addByte(player:getSex() == PLAYERSEX_MALE and 1 or 2)
			msg:addU16(offer.sexId.male)
			msg:addU16(offer.sexId.female)
		else
			msg:addU16(player:getSex() == PLAYERSEX_FEMALE and offer.sexId.female or offer.sexId.male)
		end
		local outfit = player:getOutfit()
		msg:addByte(outfit.lookHead)
		msg:addByte(outfit.lookBody)
		msg:addByte(outfit.lookLegs)
		msg:addByte(outfit.lookFeet)
		return type == GameStore.ConverType.SHOW_OUTFIT and 1 or 0
	end
	return 0
end

-- last field of an offer (15.40): u16 n x {string16 name, Visual}, the products of a bundle
local function addBundleProducts(msg, player, offer)
	local products = offer.type == GameStore.OfferTypes.OFFER_TYPE_BUNDLE and player:getClient().version >= 1540 and offer.products or {}
	msg:addU16(#products)
	for _, product in ipairs(products) do
		msg:addString(product.name, "addBundleProducts - product.name")
		addVisual(msg, player, product.offer)
	end
end

local function sendShowStoreOffers(playerId, category, redirectId, sortOrder, filter)
	local player = Player(playerId)
	if not player then
		return false
	end

	local oldProtocol = player:getClient().version < 1200
	sendCosmeticTokenOffers(player, category.offers)

	local msg = NetworkMessage()
	local haveSaleOffer = 0
	msg:addByte(GameStore.SendingPackets.S_StoreOffers)
	msg:addString(category.name, "sendShowStoreOffers - category.name")

	local categoryLimit = 65535
	if oldProtocol then
		categoryLimit = 30
	elseif category.offers then
		categoryLimit = #category.offers > categoryLimit and categoryLimit or #category.offers
	else
		categoryLimit = 0
	end

	if not oldProtocol then
		msg:addU32(redirectId or 0)
		msg:addByte(sortOrder or 0) -- order of the products: 0 keeps the one of the client
		-- the "Show All" menu: the groups of the products of the page (offer.group in the catalog), in order
		local groups, seenGroups = {}, {}
		for _, offer in ipairs(category.offers or {}) do
			if offer.group and not seenGroups[offer.group] then
				seenGroups[offer.group] = true
				groups[#groups + 1] = offer.group
			end
		end
		msg:addByte(#groups)
		for _, group in ipairs(groups) do
			msg:addString(group, "sendShowStoreOffers - group")
		end
		msg:addString(filter or "", "sendShowStoreOffers - filter") -- the group chosen in "Show All"
	end

	GameStore.rememberPage(player, category.offers or {}, function(id, offerId)
		senders.sendShowStoreOffers(id, category, offerId)
	end)

	if not category.offers then
		msg:addU16(0) -- Disable reasons
		msg:addU16(0) -- Offers
		msg:sendToPlayer(player)
		return
	end

	local disableReasons = {}
	local offers = {}
	local names = {} -- the products go in the order of the catalog, the same on every opening
	local count = 0
	for k, offer in ipairs(category.offers) do
		local name = offer.name or "Something Special"
		if not offers[name] then
			offers[name] = {}
			names[#names + 1] = name
			count = count + 1
			offers[name].offers = {}
			offers[name].state = offer.state
			offers[name].id = offer.id
			offers[name].type = offer.type
			offers[name].icons = offer.icons
			offers[name].basePrice = offer.basePrice
			offers[name].description = offer.description
			offers[name].group = offer.group
			offers[name].newUntil = offer.newUntil
			offers[name].products = offer.products
			if offer.sexId then
				offers[name].sexId = offer.sexId
			end
			if offer.itemtype then
				offers[name].itemtype = offer.itemtype
			end
		end

		local canBuy = player:canBuyOffer(offer)
		if canBuy.disabled == 1 then
			for index, disableTable in ipairs(disableReasons) do
				if canBuy.disabledReason == disableTable.reason then
					offer.disabledReadonIndex = index - 1
				end
			end

			if offer.disabledReadonIndex == nil then
				offer.disabledReadonIndex = #disableReasons
				table.insert(disableReasons, canBuy.disabledReason)
			end
		end

		table.insert(offers[name].offers, offer)
	end

	msg:addU16(#disableReasons)
	for _, reason in ipairs(disableReasons) do
		msg:addString(reason, "sendShowStoreOffers - reason")
	end

	if count > categoryLimit then
		count = categoryLimit
	end

	msg:addU16(count)
	for _, name in ipairs(names) do
		local offer = offers[name]
		if count > 0 then
			count = count - 1
			msg:addString(name, "sendShowStoreOffers - name")
			msg:addByte(#offer.offers)
			sendOfferDescription(player, offer.id and offer.id or 0xFFFF, offer.description)
			for _, off in ipairs(offer.offers) do
				xpBoostPrice = nil
				if offer.type == GameStore.OfferTypes.OFFER_TYPE_EXPBOOST then
					local playerKV = player:kv()
					local purchaseExpCount = playerKV:get(GameStore.Kv.expBoostCount) or 0
					xpBoostPrice = GameStore.ExpBoostValues[purchaseExpCount]
				end

				nameLockPrice = nil
				if offer.type == GameStore.OfferTypes.OFFER_TYPE_NAMECHANGE and player:kv():get("namelock") then
					nameLockPrice = 0
				end

				msg:addU32(off.id)
				msg:addU16(off.count or off.charges)
				msg:addU32(xpBoostPrice or nameLockPrice or GameStore.getOfferPrice(off))
				msg:addByte(off.coinType or 0x00)

				msg:addByte((off.disabledReadonIndex ~= nil) and 1 or 0)
				if off.disabledReadonIndex ~= nil then
					msg:addByte(0x01)
					msg:addU16(off.disabledReadonIndex)
					off.disabledReadonIndex = nil -- Reseting the table to nil disable reason
				end

				local state = GameStore.getOfferState(off)
				msg:addByte(state)
				if state == GameStore.States.STATE_SALE then
					msg:addU32(GameStore.getSaleEnd(off))
					msg:addU32(off.basePrice)
					haveSaleOffer = 1
				end
				if not oldProtocol and player:getClient().version >= 1540 then
					-- 15.40: after the state, a bool (assumed: the offer can be paid with Cosmetic Tokens)
					msg:addByte(off.cosmeticTokens and 1 or 0)
				end
			end

			local tryOnType = addVisual(msg, player, offer)
			msg:addByte(tryOnType) -- TryOn Type
			if not oldProtocol and player:getClient().version >= 1540 then
				msg:addString(offer.group or "", "sendShowStoreOffers - offer.group") -- the group (same bytes as u16 0 when empty)
			else
				msg:addU16(0) -- Collection
			end
			msg:addU16(GameStore.getPopularityScore(name)) -- Popularity Score
			msg:addU32(GameStore.getNewUntil(offer)) -- State New Until (timestamp)

			local configure = useOfferConfigure(offer.type)
			if configure == GameStore.ConfigureOffers.SHOW_CONFIGURE then
				msg:addByte(1)
			else
				msg:addByte(0)
			end

			addBundleProducts(msg, player, offer)
		end
	end

	if category.name == "Search" then
		msg:addByte(0) -- Too many search results
	end

	player:sendButtonIndication(haveSaleOffer, 1)
	msg:sendToPlayer(player)
	msg:delete()
end

local function sendShowStoreOffersOnOldProtocol(playerId, category)
	local player = Player(playerId)
	if not player then
		return false
	end

	local msg = NetworkMessage()
	local haveSaleOffer = 0
	msg:addByte(GameStore.SendingPackets.S_StoreOffers)
	msg:addString(category.name, "sendShowStoreOffersOnOldProtocol - category.name")

	if not category.offers then
		msg:addU16(0)
		msg:sendToPlayer(player)
		player:sendButtonIndication(haveSaleOffer, 1)
		return
	end

	local limit = 30
	local count = 0
	for _, offer in ipairs(category.offers) do
		if limit > 0 then
			-- Blocking offers that are not on coin currency. On old protocol we cannot change or validate any currency instead the default (Coin)
			if not offer.coinType or offer.coinType == GameStore.CoinType.Coin then
				count = count + 1
			end
			limit = limit - 1
		end
	end

	msg:addU16(count)
	for _, offer in ipairs(category.offers) do
		if count > 0 and offer.coinType == GameStore.CoinType.Coin then
			count = count - 1
			local name = ""
			if offer.type == GameStore.OfferTypes.OFFER_TYPE_ITEM and offer.count then
				name = offer.count .. "x "
			end

			if offer.type == GameStore.OfferTypes.OFFER_TYPE_STACKABLE and offer.count then
				name = offer.count .. "x "
			end

			name = name .. (offer.name or "Something Special")
			local disabled, disabledReason = player:canBuyOffer(offer).disabled, player:canBuyOffer(offer).disabledReason
			local playerKV = player:kv()
			local purchaseExpCount = playerKV:get(GameStore.Kv.expBoostCount) or 0
			local offerPrice = offer.type == GameStore.OfferTypes.OFFER_TYPE_EXPBOOST and GameStore.ExpBoostValues[purchaseExpCount] or (GameStore.getOfferPrice(offer) or 0xFFFF)
			msg:addU32(offer.id and offer.id or 0xFFFF)
			msg:addString(name, "sendShowStoreOffersOnOldProtocol - name")
			msg:addString(offer.description or GameStore.getDefaultDescription(offer.type, offer.count), "sendShowStoreOffersOnOldProtocol - offer.description or GameStore.getDefaultDescription(offer.type, offer.count)")
			msg:addU32(offerPrice)
			local state = GameStore.getOfferState(offer)
			msg:addByte(state)
			if state == GameStore.States.STATE_SALE then
				msg:addU32(GameStore.getSaleEnd(offer))
				msg:addU32(offer.basePrice)
				haveSaleOffer = 1
			end

			msg:addByte(disabled)
			if disabled == 1 then
				msg:addString(disabledReason, "sendShowStoreOffersOnOldProtocol - disabledReason")
			end

			if offer.type == GameStore.OfferTypes.OFFER_TYPE_MOUNT then
				msg:addByte(1)
				msg:addString((offer.name):gsub("% ", "_") .. ".png", "sendShowStoreOffersOnOldProtocol - (offer.name).png")
			elseif offer.type == GameStore.OfferTypes.OFFER_TYPE_OUTFIT then
				msg:addByte(2)
				msg:addString(offer.icons[1], "sendShowStoreOffersOnOldProtocol - offer.icons[1]")
				msg:addString(offer.icons[2], "sendShowStoreOffersOnOldProtocol - offer.icons[2]")
			else
				msg:addByte(#offer.icons)
				for k, icon in ipairs(offer.icons) do
					msg:addString(icon, "sendShowStoreOffersOnOldProtocol - icon")
				end
			end

			msg:addU16(0) -- Suboffers
		end
	end

	player:sendButtonIndication(haveSaleOffer, 1)
	msg:sendToPlayer(player)
end

local function sendStoreTransactionHistory(playerId, page, entriesPerPage)
	local player = Player(playerId)
	if not player then
		return false
	end

	local entries = GameStore.retrieveHistoryEntries(player:getAccountId(), page, entriesPerPage) -- this makes everything easy!
	if #entries == 0 then
		return addPlayerEvent(sendStoreError, 250, playerId, GameStore.StoreErrors.STORE_ERROR_HISTORY, "You don't have any entries yet.")
	end

	local oldProtocol = player:getClient().version < 1200
	local totalEntries = GameStore.retrieveHistoryTotalPages(player:getAccountId())
	local totalPages = math.ceil(totalEntries / entriesPerPage)

	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_OpenTransactionHistory)
	msg:addU32(totalPages > 0 and page - 1 or 0x0) -- current page
	msg:addU32(totalPages > 0 and totalPages or 0x0) -- total page
	msg:addByte(#entries)

	for k, entry in ipairs(entries) do
		if not oldProtocol then
			msg:addU32(entry.id or 0) -- asked back by the "Details" button
		end
		msg:addU32(entry.time)
		msg:addByte(entry.mode) -- 0 = normal, 1 = gift, 2 = refund
		msg:add32(entry.amount)
		if not oldProtocol then
			msg:addByte(entry.type or 0x00) -- 0 = transferable tibia coin, 1 = normal tibia coin
		end
		msg:addString(entry.description, "sendStoreTransactionHistory - entry.description")
		if not oldProtocol then
			-- rows with a "Details" button, asked by 0xC9 (parsers.lua, parseGetTransactionDetails)
			msg:addByte((entry.description == "Transferred via the Market" or entry.description == "Purchased via the Market") and 1 or 0)
		end
	end
	msg:sendToPlayer(player)
end

local function sendStorePurchaseSuccessful(playerId, message)
	local player = Player(playerId)
	if not player then
		return false
	end

	local oldProtocol = player:getClient().version < 1200
	local transferableCoins = player:getTransferableCoins()
	local regularCoins = player:getTibiaCoins()
	local totalCoins = regularCoins + transferableCoins
	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_CompletePurchase)
	msg:addByte(0x00)
	msg:addString(message, "sendStorePurchaseSuccessful - message")
	if oldProtocol then
		-- Send all coins can be used for buy store offers
		msg:addU32(totalCoins)
		-- Send transferable coins can be used on transfer
		msg:addU32(transferableCoins)
	end

	msg:sendToPlayer(player)
end

local function sendStoreError(playerId, errorType, message)
	local player = Player(playerId)
	if not player then
		return false
	end

	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_StoreError)
	msg:addByte(errorType)
	msg:addString(message, "sendStoreError - message")
	msg:sendToPlayer(player)
end

local function sendStoreBalanceUpdating(playerId, updating)
	local player = Player(playerId)
	if not player then
		return false
	end

	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_CoinBalanceUpdating)
	msg:addByte(0x00)
	msg:sendToPlayer(player)

	if updating then
		sendUpdatedStoreBalances(playerId)
	end
end

local function sendUpdatedStoreBalances(playerId)
	local player = Player(playerId)
	if not player then
		return false
	end

	local transferableCoins = player:getTransferableCoins()
	local regularCoins = player:getTibiaCoins()
	local totalCoins = regularCoins + transferableCoins

	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_CoinBalanceUpdating)
	msg:addByte(0x01)

	msg:addByte(GameStore.SendingPackets.S_CoinBalance)
	msg:addByte(0x01)

	-- Send total of coins that can be used in store purchases.
	msg:addU32(totalCoins)
	-- Send transferable subset (used in market/gift and transferable-only checks).
	msg:addU32(transferableCoins)

	local oldProtocol = player:getClient().version < 1200
	if not oldProtocol then
		-- How many are reserved for a Character Auction
		msg:addU32(player:getReservedCoins() or 0)
	end

	msg:sendToPlayer(player)
end

-- 0xE1 REQUESTPURCHASEDATA, 15.40 (client.exe 14066f4e0): u32 offer, bool, u8 type, then the data of types 2, 4, 6.
-- data.payWithTokens: the bool of the packet, the currency of the button that was clicked. The rest by type:
--   type 2: { express = bool, worlds = { { name, premium, locked, pvpType } }, hindrances = { 5 bools } }
--   type 4: { characters = { { name, world, vocation, level } } }
--   type 6: { text = string }
local function sendRequestPurchaseData(playerId, offerId, type, data)
	local player = Player(playerId)
	if not player then
		return false
	end

	data = data or {}
	local purchaseTypes = GameStore.PurchaseDataTypes
	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_RequestPurchaseData)
	msg:addU32(offerId)
	if player:getClient().version >= 1540 then
		msg:addByte(data.payWithTokens and 1 or 0)
	end
	msg:addByte(type)
	if player:getClient().version >= 1540 then
		if type == purchaseTypes.WORLD_TRANSFER then
			msg:addByte(data.express and 1 or 0)
			local worlds = data.worlds or {}
			local count = math.min(#worlds, 255)
			msg:addByte(count)
			for i = 1, count do
				local world = worlds[i]
				msg:addString(world.name or "", "sendRequestPurchaseData - world.name")
				msg:addByte(world.premium and 1 or 0)
				msg:addByte(world.locked and 1 or 0)
				msg:addByte(world.pvpType or 0)
			end
			-- 1 = the character has it: red skull, black skull, guild leader, house owner, Tibia Coin offers
			local hindrances = data.hindrances or {}
			for i = 1, 5 do
				msg:addByte(hindrances[i] and 1 or 0)
			end
		elseif type == purchaseTypes.MAIN_CHARACTER_CHANGE then
			local characters = data.characters or {}
			local count = math.min(#characters, 255)
			msg:addByte(count)
			for i = 1, count do
				local character = characters[i]
				msg:addString(character.name or "", "sendRequestPurchaseData - character.name")
				msg:addString(character.world or "", "sendRequestPurchaseData - character.world")
				msg:addString(character.vocation or "", "sendRequestPurchaseData - character.vocation")
				msg:addU16(math.min(character.level or 0, 0xFFFF))
			end
		elseif type == purchaseTypes.TEXT then
			msg:addString(data.text or "", "sendRequestPurchaseData - text")
		end
	end
	msg:sendToPlayer(player)
end

-- 0xCB TRANSACTIONDETAILS, 15.40 (client.exe 140664030): u32 transaction, u8 form.
-- form 0 (one transaction): u32 date, string16 description, string16 character, s32 coins, u64 piece price, s64 gold
-- form 1 (an offer sold in parts): string16 character, u32 total, u32 sold, u32 still in the Market,
--   u64 piece price, u64 received gold, u16 n x {u32 date, string16 description, u8 currency, s64 balance}
-- The fields are the properties of the dialog of the client (14058b8b0).
local function sendTransactionDetails(playerId, transactionId, details)
	local player = Player(playerId)
	if not player then
		return false
	end

	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_TransactionDetails)
	msg:addU32(transactionId)
	if not details.parts then
		msg:addByte(0)
		msg:addU32(details.time or 0)
		msg:addString(details.description or "", "sendTransactionDetails - description")
		msg:addString(details.character or "", "sendTransactionDetails - character")
		msg:add32(details.coins or 0) -- negative: coins sold
		msg:addU64(details.piecePrice or 0)
		msg:add64(details.gold or 0) -- positive: gold received
	else
		msg:addByte(1)
		msg:addString(details.character or "", "sendTransactionDetails - character")
		msg:addU32(details.totalCoins or 0)
		msg:addU32(details.soldCoins or 0)
		msg:addU32(details.coinsInMarket or 0)
		msg:addU64(details.piecePrice or 0)
		msg:addU64(details.receivedGold or 0)
		local count = math.min(#details.parts, 0xFFFF)
		msg:addU16(count)
		for i = 1, count do
			local part = details.parts[i]
			msg:addU32(part.time or 0)
			msg:addString(part.description or "", "sendTransactionDetails - part.description")
			msg:addByte(part.currency) -- GameStore.TransactionCurrency
			msg:add64(part.balance or 0)
		end
	end
	msg:sendToPlayer(player)
end

-- 0xDB HIRELING_NAMECHANGE, 15.40 (client.exe 1406630f0): u32, u32. The client answers with 0xEC (name, the same two
-- u32). The client does not use them: here the first is the offer, the second the hireling.
local function sendHirelingNameChange(playerId, offerId, hirelingId)
	local player = Player(playerId)
	if not player then
		return false
	end

	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_HirelingNameChange)
	msg:addU32(offerId)
	msg:addU32(hirelingId)
	msg:sendToPlayer(player)
end

local function getHomeOffers(playerId)
	local player = Player(playerId)
	if not player then
		return {}
	end

	local GameStoreCategories = GameStore.Categories

	local offers = {}
	if GameStoreCategories then
		for _, category in ipairs(GameStoreCategories) do
			if category.offers then
				for _, offer in ipairs(category.offers) do
					if offer.home then
						table.insert(offers, offer)
					end
				end
			end
		end
	end

	return offers
end

local function sendHomePage(playerId)
	local player = Player(playerId)
	if not player then
		return
	end

	local msg = NetworkMessage()
	msg:addByte(GameStore.SendingPackets.S_StoreOffers)

	msg:addString("Home", "sendHomePage - Home")
	msg:addU32(0x0)
	msg:addByte(0x0)
	msg:addByte(0x0)
	msg:addU16(0x00)

	local disableReasons = {}
	local homeOffers = getHomeOffers(player:getId())
	GameStore.rememberPage(player, homeOffers, function(id)
		senders.sendHomePage(id)
	end)
	for _, offer in pairs(homeOffers) do
		local canBuy = player:canBuyOffer(offer)
		if canBuy.disabled == 1 then
			for index, disableTable in ipairs(disableReasons) do
				if canBuy.disabledReason == disableTable.reason then
					offer.disabledReadonIndex = index - 1
				end
			end

			if offer.disabledReadonIndex == nil then
				offer.disabledReadonIndex = #disableReasons
				table.insert(disableReasons, canBuy.disabledReason)
			end
		end
	end

	msg:addU16(#disableReasons)
	for _, reason in ipairs(disableReasons) do
		msg:addString(reason, "sendHomePage - reason")
	end

	msg:addU16(#homeOffers)
	for _, offer in pairs(homeOffers) do
		local playerKV = player:kv()
		local purchaseExpCount = playerKV:get(GameStore.Kv.expBoostCount) or 0
		local offerPrice = offer.type == GameStore.OfferTypes.OFFER_TYPE_EXPBOOST and GameStore.ExpBoostValues[purchaseExpCount] or GameStore.getOfferPrice(offer)
		if offer.type == GameStore.OfferTypes.OFFER_TYPE_NAMECHANGE and player:kv():get("namelock") then
			offerPrice = 0
		end

		msg:addString(offer.name, "sendHomePage - offer.name")
		msg:addByte(0x1)
		msg:addU32(offer.id or 0)
		msg:addU16(offer.count or offer.charges or 1)
		msg:addU32(offerPrice)
		msg:addByte(offer.coinType or 0x00)

		msg:addByte((offer.disabledReadonIndex ~= nil) and 1 or 0)
		if offer.disabledReadonIndex ~= nil then
			msg:addByte(0x01)
			msg:addU16(offer.disabledReadonIndex)
			offer.disabledReadonIndex = nil
		end

		local official1540 = player:getClient().version >= 1540
		local state = GameStore.getOfferState(offer)
		msg:addByte(state)
		if state == GameStore.States.STATE_SALE and official1540 then
			-- 15.40: the sale state is followed by the end of the sale and the base price
			msg:addU32(GameStore.getSaleEnd(offer))
			msg:addU32(offer.basePrice)
		end
		if official1540 then
			msg:addByte(offer.cosmeticTokens and 1 or 0)
		end

		-- the same fields of the offers of a category
		msg:addByte(addVisual(msg, player, offer)) -- TryOn Type
		msg:addString(offer.group or "", "sendHomePage - offer.group")
		msg:addU16(GameStore.getPopularityScore(offer.name))
		msg:addU32(GameStore.getNewUntil(offer))
		msg:addByte(useOfferConfigure(offer.type) == GameStore.ConfigureOffers.SHOW_CONFIGURE and 1 or 0)
		addBundleProducts(msg, player, offer)
	end

	local banner = HomeBanners
	msg:addByte(#banner.images)
	for index, image in ipairs(banner.images) do
		-- banner type 4: the click opens the offer with this id (0 = no destination)
		local offerId = 0
		local targetName = banner.offers and banner.offers[index]
		if targetName then
			local target = GameStore.getOffersByName(targetName)[1]
			if target and type(target.id) == "number" then
				offerId = target.id
			end
		end
		msg:addString(image, "sendHomePage - image")
		msg:addByte(GameStore.ActionType.OPEN_OFFER)
		msg:addU32(offerId)
		msg:addByte(0) -- sort order
		msg:addByte(GameStore.DeepLinkSource.FEATURED_OFFER)
	end

	msg:addByte(banner.delay)

	msg:sendToPlayer(player)
end

senders.getCategoriesRook = getCategoriesRook
senders.openStore = openStore
senders.sendOfferDescription = sendOfferDescription
senders.sendShowStoreOffers = sendShowStoreOffers
senders.sendStoreTransactionHistory = sendStoreTransactionHistory
senders.sendStorePurchaseSuccessful = sendStorePurchaseSuccessful
senders.sendStoreError = sendStoreError
senders.sendStoreBalanceUpdating = sendStoreBalanceUpdating
senders.sendUpdatedStoreBalances = sendUpdatedStoreBalances
senders.sendRequestPurchaseData = sendRequestPurchaseData
senders.sendTransactionDetails = sendTransactionDetails
senders.sendHirelingNameChange = sendHirelingNameChange
senders.sendShowStoreOffersOnOldProtocol = sendShowStoreOffersOnOldProtocol
senders.sendHomePage = sendHomePage
senders.getHomeOffers = getHomeOffers

return senders
