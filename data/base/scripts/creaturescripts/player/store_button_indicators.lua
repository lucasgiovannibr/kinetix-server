-- Packet 0x19 (15.40, two bools): flags "sale" and "new" over the Store button of the client.
-- Sale: some offer in state SALE that has not expired (GameStore.isOnSale, the rule of the Store pages);
-- new: some offer in state NEW.
local PACKET_STORE_BUTTON_INDICATORS = 0x19

-- Packet 0xA8 (15.40): where the Store button of the client opens the Store. The body is the target of the 0xFB
-- request (GameStore.ActionType and its data), then the sort order and the source (u8 each).
-- STORE_DEEPLINK fixes the target; nil picks it from the catalog: the first offer on sale, else the first new one,
-- else nothing is sent (the button opens the Home). Examples:
--   { type = GameStore.ActionType.OPEN_CATEGORY, category = "Mounts", subCategory = "" }
--   { type = GameStore.ActionType.OPEN_OFFER, offerId = 12345 }
--   { type = GameStore.ActionType.OPEN_SEARCH, text = "exercise" }
local PACKET_STORE_DEEPLINK = 0xA8
local STORE_DEEPLINK = nil
local DEEPLINK_SORT_ORDER = 0 -- keeps the order of the client

local function getStoreButtonIndicators()
	local isSale, isNew = false, false
	for _, category in ipairs(GameStore and GameStore.Categories or {}) do
		for _, offer in ipairs(category.offers or {}) do
			if offer.state == GameStore.States.STATE_NEW then
				isNew = true
			elseif GameStore.isOnSale(offer) then
				isSale = true
			end
		end
	end
	return isSale, isNew
end

-- the first offer on sale (same rule as above), else the first new one
local function getFeaturedOfferId()
	local newOfferId
	for _, category in ipairs(GameStore and GameStore.Categories or {}) do
		for _, offer in ipairs(category.offers or {}) do
			if type(offer.id) == "number" and offer.id > 0 then
				if GameStore.isOnSale(offer) then
					return offer.id
				elseif offer.state == GameStore.States.STATE_NEW and not newOfferId then
					newOfferId = offer.id
				end
			end
		end
	end
	return newOfferId
end

local function getStoreDeepLink()
	if STORE_DEEPLINK then
		return STORE_DEEPLINK
	end
	local offerId = getFeaturedOfferId()
	if offerId then
		return { type = GameStore.ActionType.OPEN_OFFER, offerId = offerId }
	end
	return nil
end

local function sendStoreDeepLink(player)
	local link = getStoreDeepLink()
	if not link or not GameStore or not GameStore.ActionType then
		return
	end
	local actions = GameStore.ActionType
	local msg = NetworkMessage()
	msg:addByte(PACKET_STORE_DEEPLINK)
	msg:addByte(link.type)
	if link.type == actions.OPEN_CATEGORY_LINK or link.type == actions.OPEN_OFFER_LINK then
		msg:addByte(link.value or 0)
	elseif link.type == actions.OPEN_CATEGORY then
		msg:addString(link.category or "")
		msg:addString(link.subCategory or "")
	elseif link.type == actions.OPEN_OFFER then
		msg:addU32(link.offerId or 0)
	elseif link.type == actions.OPEN_SEARCH then
		msg:addString(link.text or "")
	end
	msg:addByte(DEEPLINK_SORT_ORDER)
	msg:addByte(GameStore.DeepLinkSource.STORE_BUTTON)
	msg:sendToPlayer(player)
end

local storeButtonIndicatorsLogin = CreatureEvent("StoreButtonIndicatorsLogin")

function storeButtonIndicatorsLogin.onLogin(player)
	if player:getClient().version < 1540 then
		return true
	end
	local isSale, isNew = getStoreButtonIndicators()
	local msg = NetworkMessage()
	msg:addByte(PACKET_STORE_BUTTON_INDICATORS)
	msg:addByte(isSale and 1 or 0)
	msg:addByte(isNew and 1 or 0)
	msg:sendToPlayer(player)
	sendStoreDeepLink(player)
	return true
end

storeButtonIndicatorsLogin:register()
