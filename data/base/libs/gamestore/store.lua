local store = {}

local function getCategoryByName(name)
	for k, category in ipairs(GameStore.Categories) do
		if category.name:lower() == name:lower() then
			if not category.offers then
				return GameStore.getCategoryByName(category.subclasses[1])
			end
			return category
		end
	end
	return nil
end

-- id of the Store offer that sells an outfit (either sex): the full outfit first, then the basic one
local function getOfferIdByOutfitLookType(lookType)
	local best
	for _, category in ipairs(GameStore.Categories) do
		for _, offer in ipairs(category.offers or {}) do
			local sexId = offer.sexId
			if type(sexId) == "table" and (sexId.male == lookType or sexId.female == lookType) and type(offer.id) == "number" then
				if offer.type == GameStore.OfferTypes.OFFER_TYPE_OUTFIT then
					return offer.id
				end
				best = best or offer.id
			end
		end
	end
	return best
end

local function getCategoryByOffer(id)
	for Cat_k, category in ipairs(GameStore.Categories) do
		if category.offers then
			for Off_k, offer in ipairs(category.offers) do
				if type(offer.id) == "number" then
					if offer.id == id then
						if not category.offers then
							return GameStore.getCategoryByName(category.subclasses[1])
						end
						return category
					end
				elseif type(offer.id) == "table" then
					for m, offerId in pairs(offer.id) do
						-- in case of outfits we have offer.id = {male = ..., female = ...}
						if offerId == id then
							if not category.offers then
								return GameStore.getCategoryByName(category.subclasses[1])
							end
							return category
						end
					end
				end
			end
		end
	end
	return nil
end

local function getOfferById(id)
	for Cat_k, category in ipairs(GameStore.Categories) do
		if category.offers then
			for Off_k, offer in ipairs(category.offers) do
				if type(offer.id) == "number" then
					if offer.id == id then
						return offer
					end
				elseif type(offer.id) == "table" and (offer.type == GameStore.OfferTypes.OFFER_TYPE_OUTFIT or offer.type == GameStore.OfferTypes.OFFER_TYPE_OUTFIT_ADDON) then
					for m, offerId in pairs(offer.id) do
						-- in case of outfits we have offer.id = {male = ..., female = ...}
						if offerId == id then
							return offer
						end
					end

					-- case multi offer
				elseif type(offer.id) == "table" then
					local newoffer = offer
					for i = 1, #offer.id do
						local offerId = offer.id[i]
						if offerId == id then
							newoffer.id = offerId
							newoffer.price = offer.price[i]
							return newoffer
						end
					end
				end
			end
		end
	end
	return nil
end

-- Using for multi offer
local function getOffersByName(name)
	local offers = {}
	for Cat_k, category in ipairs(GameStore.Categories) do
		if category.offers then
			for Off_k, offer in ipairs(category.offers) do
				if offer.name:lower() == name:lower() then
					table.insert(offers, offer)
				end
			end
		end
	end
	return offers
end

-- offer of the catalog by its name and, when the name is sold in more than one amount, by the amount
local function findOffer(name, count)
	for _, offer in ipairs(GameStore.getOffersByName(name)) do
		if count == nil or (offer.count or offer.charges or 1) == count then
			return offer
		end
	end
	return nil
end

-- turns the products of the bundles (names) into the offers they point to; called once, after the catalog is loaded
local function resolveBundles()
	for _, category in ipairs(GameStore.Categories) do
		for _, bundle in ipairs(category.offers or {}) do
			if bundle.type == GameStore.OfferTypes.OFFER_TYPE_BUNDLE then
				if type(bundle.products) ~= "table" or #bundle.products == 0 then
					error(string.format("Bundle %s has no products", bundle.name))
				end
				for _, product in ipairs(bundle.products) do
					local offer = type(product.offer) == "table" and product.offer or findOffer(product.offer, product.count)
					if not offer then
						error(string.format("Bundle %s: there is no offer %s (%s)", bundle.name, tostring(product.offer), tostring(product.count or "any amount")))
					end
					if not GameStore.BundleProductTypes[offer.type] then
						error(string.format("Bundle %s: %s cannot be part of a bundle", bundle.name, offer.name))
					end
					product.offer = offer
					local amount = offer.type ~= GameStore.OfferTypes.OFFER_TYPE_CHARGES and offer.count or 1
					product.name = product.name or (amount > 1 and amount .. "x " or "") .. offer.name
				end
			end
		end
	end
end

local function haveCategoryRook()
	for Cat_k, category in ipairs(GameStore.Categories) do
		if category.offers and category.rookgaard then
			return true
		end
	end

	return false
end

local function haveOfferRook(id)
	for Cat_k, category in ipairs(GameStore.Categories) do
		if category.offers and category.rookgaard then
			for Off_k, offer in ipairs(category.offers) do
				if offer.id == id then
					return true
				end
			end
		end
	end
	return nil
end

local function insertHistory(accountId, mode, description, coinAmount, coinType)
	return db.query(string.format("INSERT INTO `store_history`(`account_id`, `mode`, `description`, `coin_type`, `coin_amount`, `time`) VALUES (%s, %s, %s, %s, %s, %s)", accountId, mode, db.escapeString(description), coinType, coinAmount, os.time()))
end

-- Popularity of the products: how many times each one was bought (rows of store_history that took coins or
-- tokens, description = product name, optionally followed by " (detail)"). Read at most every 10 minutes.
local POPULARITY_REFRESH_SECONDS = 600
local popularity = { loadedAt = 0, counts = {} }

local function loadPopularity()
	local counts = {}
	local resultId = db.storeQuery("SELECT `description`, COUNT(*) AS `total` FROM `store_history` WHERE `coin_amount` < 0 GROUP BY `description`")
	if resultId then
		repeat
			local name = Result.getString(resultId, "description"):gsub(" %(.*%)$", "")
			counts[name] = (counts[name] or 0) + Result.getNumber(resultId, "total")
		until not Result.next(resultId)
		Result.free(resultId)
	end
	popularity.counts = counts
	popularity.loadedAt = os.time()
end

-- score sent in the "popularity" field of the offers (u16)
local function getPopularityScore(name)
	if os.time() - popularity.loadedAt >= POPULARITY_REFRESH_SECONDS then
		loadPopularity()
	end
	return math.min(popularity.counts[name] or 0, 0xFFFF)
end

-- "new until" of the offers (u32 timestamp): offers in state NEW count as new until `newUntil` of the catalog, or
-- for 30 days from now when the catalog gives none (ASSUMED(15.40): the catalog has no release dates)
local NEW_OFFER_DAYS = 30
local function getNewUntil(offer)
	if offer.state ~= GameStore.States.STATE_NEW then
		return 0
	end
	return offer.newUntil or (os.time() + NEW_OFFER_DAYS * 86400)
end

local function retrieveHistoryTotalPages(accountId)
	local resultId = db.storeQuery("SELECT count(id) as total FROM store_history WHERE account_id = " .. accountId)
	if not resultId then
		return 0
	end

	local totalPages = Result.getNumber(resultId, "total")
	Result.free(resultId)
	return totalPages
end

local function retrieveHistoryEntries(accountId, currentPage, entriesPerPage)
	local entries = {}
	local offset = currentPage > 1 and entriesPerPage * (currentPage - 1) or 0

	local resultId = db.storeQuery("SELECT * FROM `store_history` WHERE `account_id` = " .. accountId .. " ORDER BY `time` DESC LIMIT " .. offset .. ", " .. entriesPerPage .. ";")
	if resultId then
		repeat
			local entry = {
				mode = Result.getNumber(resultId, "mode"),
				description = Result.getString(resultId, "description"),
				amount = Result.getNumber(resultId, "coin_amount"),
				type = Result.getNumber(resultId, "coin_type"),
				time = Result.getNumber(resultId, "time"),
				id = Result.getNumber(resultId, "id"),
			}
			table.insert(entries, entry)
		until not Result.next(resultId)
		Result.free(resultId)
	end
	return entries
end

local function getDefaultDescription(offerType, count)
	local t, descList = GameStore.OfferTypes
	if offerType == t.OFFER_TYPE_OUTFIT or offerType == t.OFFER_TYPE_OUTFIT_ADDON then
		descList = GameStore.DefaultDescriptions.OUTFIT
	elseif offerType == t.OFFER_TYPE_MOUNT then
		descList = GameStore.DefaultDescriptions.MOUNT
	elseif offerType == t.OFFER_TYPE_NAMECHANGE then
		descList = GameStore.DefaultDescriptions.NAMECHANGE
	elseif offerType == t.OFFER_TYPE_SEXCHANGE then
		descList = GameStore.DefaultDescriptions.SEXCHANGE
	elseif offerType == t.OFFER_TYPE_EXPBOOST then
		descList = GameStore.DefaultDescriptions.EXPBOOST
	elseif offerType == t.OFFER_TYPE_PREYSLOT then
		descList = GameStore.DefaultDescriptions.PREYSLOT
	elseif offerType == t.OFFER_TYPE_PREYBONUS then
		descList = GameStore.DefaultDescriptions.PREYBONUS
	elseif offerType == t.OFFER_TYPE_TEMPLE then
		descList = GameStore.DefaultDescriptions.TEMPLE
	end

	if not descList or #descList == 0 then
		return ""
	end

	return descList[math.floor(math.random(1, #descList))] or ""
end

local function resolveState(state, context)
	if state == nil then
		return GameStore.States.STATE_NONE
	end

	for _, value in pairs(GameStore.States) do
		if value == state then
			return state
		end
	end

	local message = "Invalid Game Store state"
	if context then
		message = message .. " (" .. context .. ")"
	end

	error(message .. ": " .. tostring(state))
end

-- Last second of a sale. validUntil: a date "2026-12-31" (the sale ends for good) or a day of the month (the sale
-- comes back every month from day 1 to that day; 31 = always on).
local function getSaleEnd(offer)
	local validUntil = offer.validUntil
	if type(validUntil) == "string" then
		local year, month, day = validUntil:match("^(%d%d%d%d)%-(%d%d)%-(%d%d)$")
		if not year then
			return nil
		end
		return os.time({ year = tonumber(year), month = tonumber(month), day = tonumber(day), hour = 23, min = 59, sec = 59 })
	elseif type(validUntil) == "number" then
		local today = os.date("*t")
		return os.time({ year = today.year, month = today.month, day = validUntil, hour = 23, min = 59, sec = 59 })
	end
	return nil
end

local function isOnSale(offer)
	if offer.state ~= GameStore.States.STATE_SALE or not offer.basePrice then
		return false
	end
	local saleEnd = getSaleEnd(offer)
	return saleEnd ~= nil and os.time() <= saleEnd
end

-- the price to show and to charge: the sale price only while the sale lasts, then the base price again
local function getOfferPrice(offer)
	if offer.state == GameStore.States.STATE_SALE and offer.basePrice and not isOnSale(offer) then
		return offer.basePrice
	end
	return offer.price
end

-- The page each player has on screen (by player id): the sale prices it shows and how to send it again. The buy packet
-- does not carry a price, so this is how a purchase is never charged above what the player was seeing when a sale ends.
local shownPages = {}

local function rememberPage(player, offers, resend)
	local prices = {}
	for _, offer in ipairs(offers) do
		-- the price of the XP Boost follows how many were bought, not the catalog
		if isOnSale(offer) and offer.type ~= GameStore.OfferTypes.OFFER_TYPE_EXPBOOST then
			prices[offer.id] = offer.price
		end
	end
	shownPages[player:getId()] = { prices = prices, resend = resend }
end

-- whether price is above the one on the page of the player (only offers shown on sale can become more expensive)
local function isAboveShownPrice(player, offer, price)
	local page = shownPages[player:getId()]
	local shown = page and page.prices[offer.id]
	return shown ~= nil and price > shown
end

-- called by addPlayerEvent, which hands over the player and not its id
local function resendPage(player, offerId)
	local page = shownPages[player:getId()]
	if page then
		page.resend(player:getId(), offerId)
	end
end

-- the state to show: none after the end of the sale
local function getOfferState(offer)
	if offer.state == GameStore.States.STATE_SALE and not isOnSale(offer) then
		return GameStore.States.STATE_NONE
	end
	return offer.state or GameStore.States.STATE_NONE
end

local function checkSale(offer)
	if offer.state ~= GameStore.States.STATE_SALE then
		return
	end
	if type(offer.basePrice) ~= "number" or offer.price >= offer.basePrice then
		error(string.format("The sale of %s needs a price below basePrice", tostring(offer.name)))
	end
	if not getSaleEnd(offer) then
		error(string.format('The sale of %s needs validUntil: a date "YYYY-MM-DD" or a day of the month', tostring(offer.name)))
	end
end

local function normalizeOffer(offer)
	if type(offer.type) ~= "number" then
		offer.type = GameStore.OfferTypes.OFFER_TYPE_NONE
	end

	if offer.coinType == nil then
		offer.coinType = GameStore.CoinType.Transferable
	else
		local isValidCoinType = false
		for _, value in pairs(GameStore.CoinType) do
			if value == offer.coinType then
				isValidCoinType = true
				break
			end
		end
		if not isValidCoinType then
			error(string.format("Invalid Game Store coin type: %s", tostring(offer.coinType)))
		end
	end

	offer.state = GameStore.resolveState(offer.state)
	GameStore.checkSale(offer)

	local description = offer.description
	if description == nil or description == "" then
		local defaultDescription = GameStore.getDefaultDescription(offer.type, offer.count)
		if defaultDescription ~= "" then
			description = defaultDescription
		else
			description = description or ""
		end
	end
	offer.description = description

	return offer
end

local function canUseHirelingName(name)
	local result = {
		ability = false,
	}
	if name:len() < 3 or name:len() > 18 then
		result.reason = "The length of the hireling name must be between 3 and 18 characters."
		return result
	end

	local match = name:gmatch("%s+")
	local count = 0
	for v in match do
		count = count + 1
	end

	local matchtwo = name:match("^%s+")
	if matchtwo then
		result.reason = "The hireling name can't have whitespace at begin."
		return result
	end

	local matchthree = name:match("[^a-zA-Z ]")
	if matchthree then
		result.reason = "The hireling name has invalid characters"
		return result
	end

	if count > 1 then
		result.reason = "The hireling name have more than 1 whitespace."
		return result
	end

	-- just copied from znote aac.
	local words = { "owner", "gamemaster", "hoster", "admin", "staff", "tibia", "account", "god", "anal", "ass", "fuck", "sex", "hitler", "pussy", "dick", "rape", "adm", "cm", "gm", "tutor", "counsellor" }
	local split = name:split(" ")
	for wordIndex, word in ipairs(words) do
		for partIndex, nameWord in ipairs(split) do
			if nameWord:lower() == word then
				result.reason = "You can't use word \"" .. word .. '" in your hireling name.'
				return result
			end
		end
	end

	local tmpName = name:gsub("%s+", "")
	for i = 1, #words do
		if tmpName:lower():find(words[i]) then
			result.reason = "You can't use word \"" .. words[i] .. '" with whitespace in your hireling name.'
			return result
		end
	end

	result.ability = true
	return result
end

local function canChangeToName(name)
	local result = {
		ability = false,
	}

	if name:len() < 3 or name:len() > 29 then
		result.reason = "The length of your new name must be between 3 and 29 characters."
		return result
	end

	local match = name:gmatch("%s+")
	local count = 0
	for _ in match do
		count = count + 1
	end

	local matchtwo = name:match("^%s+")
	if matchtwo then
		result.reason = "Your new name can't have whitespace at the beginning."
		return result
	end

	if count > 2 then
		result.reason = "Your new name can't have more than 2 spaces."
		return result
	end

	if name:match("%s%s") then
		result.reason = "Your new name can't have consecutive spaces."
		return result
	end

	-- just copied from znote aac.
	local words = { "owner", "gamemaster", "hoster", "admin", "staff", "tibia", "account", "god", "anal", "ass", "fuck", "sex", "hitler", "pussy", "dick", "rape", "adm", "cm", "gm", "tutor", "counsellor" }
	local split = name:split(" ")
	for _, word in ipairs(words) do
		for _, nameWord in ipairs(split) do
			if nameWord:lower() == word then
				result.reason = "You can't use the word '" .. word .. "' in your new name."
				return result
			end
		end
	end

	local tmpName = name:gsub("%s+", "")
	for _, word in ipairs(words) do
		if tmpName:lower():find(word) then
			result.reason = "You can't use the word '" .. word .. "' even with spaces in your new name."
			return result
		end
	end

	if MonsterType(name) then
		result.reason = "Your new name '" .. name .. "' can't be a monster's name."
		return result
	elseif Npc(name) then
		result.reason = "Your new name '" .. name .. "' can't be an NPC's name."
		return result
	end

	local letters = "{}|_*+-=<>0123456789@#%^&()/*'\\.,:;~!\"$"
	for i = 1, letters:len() do
		local c = letters:sub(i, i)
		for j = 1, name:len() do
			local m = name:sub(j, j)
			if m == c then
				result.reason = "You can't use this character '" .. c .. "' in your new name."
				return result
			end
		end
	end

	result.ability = true
	return result
end

--

store.getCategoryByName = getCategoryByName
store.getCategoryByOffer = getCategoryByOffer
store.getOfferIdByOutfitLookType = getOfferIdByOutfitLookType
store.getOfferById = getOfferById
store.getOffersByName = getOffersByName
store.resolveBundles = resolveBundles
store.haveCategoryRook = haveCategoryRook
store.haveOfferRook = haveOfferRook
store.insertHistory = insertHistory
store.getPopularityScore = getPopularityScore
store.getNewUntil = getNewUntil
store.retrieveHistoryTotalPages = retrieveHistoryTotalPages
store.retrieveHistoryEntries = retrieveHistoryEntries
store.getDefaultDescription = getDefaultDescription
store.resolveState = resolveState
store.normalizeOffer = normalizeOffer
store.getSaleEnd = getSaleEnd
store.isOnSale = isOnSale
store.getOfferPrice = getOfferPrice
store.getOfferState = getOfferState
store.rememberPage = rememberPage
store.isAboveShownPrice = isAboveShownPrice
store.resendPage = resendPage
store.checkSale = checkSale
store.canUseHirelingName = canUseHirelingName
store.canChangeToName = canChangeToName

return store
