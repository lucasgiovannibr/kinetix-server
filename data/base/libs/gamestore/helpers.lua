local constants = require("gamestore.constants")

local helpers = {}

function helpers.convertType(type)
	local types = {
		[constants.OfferTypes.OFFER_TYPE_OUTFIT] = constants.ConverType.SHOW_OUTFIT,
		[constants.OfferTypes.OFFER_TYPE_OUTFIT_ADDON] = constants.ConverType.SHOW_OUTFIT,
		[constants.OfferTypes.OFFER_TYPE_MOUNT] = constants.ConverType.SHOW_MOUNT,
		[constants.OfferTypes.OFFER_TYPE_ITEM] = constants.ConverType.SHOW_ITEM,
		[constants.OfferTypes.OFFER_TYPE_STACKABLE] = constants.ConverType.SHOW_ITEM,
		[constants.OfferTypes.OFFER_TYPE_HOUSE] = constants.ConverType.SHOW_ITEM,
		[constants.OfferTypes.OFFER_TYPE_CHARGES] = constants.ConverType.SHOW_ITEM,
		[constants.OfferTypes.OFFER_TYPE_HIRELING] = constants.ConverType.SHOW_HIRELING,
		[constants.OfferTypes.OFFER_TYPE_ITEM_BED] = constants.ConverType.SHOW_NONE,
		[constants.OfferTypes.OFFER_TYPE_ITEM_UNIQUE] = constants.ConverType.SHOW_ITEM,
	}

	if not types[type] then
		return constants.ConverType.SHOW_NONE
	end

	return types[type]
end

function helpers.useOfferConfigure(type)
	local types = {
		[constants.OfferTypes.OFFER_TYPE_NAMECHANGE] = constants.ConfigureOffers.SHOW_CONFIGURE,
		[constants.OfferTypes.OFFER_TYPE_HIRELING] = constants.ConfigureOffers.SHOW_CONFIGURE,
		-- OFFER_TYPE_HIRELING_NAMECHANGE is bought with "Buy": the name is asked afterwards by 0xDB (15.40)
		[constants.OfferTypes.OFFER_TYPE_HIRELING_SEXCHANGE] = constants.ConfigureOffers.SHOW_CONFIGURE,
		[constants.OfferTypes.OFFER_TYPE_WORLD_TRANSFER] = constants.ConfigureOffers.SHOW_CONFIGURE,
		[constants.OfferTypes.OFFER_TYPE_MAIN_CHARACTER_CHANGE] = constants.ConfigureOffers.SHOW_CONFIGURE,
	}

	if not types[type] then
		return constants.ConfigureOffers.SHOW_NORMAL
	end

	return types[type]
end

-- Offers paid by their own function when the dialog of the purchase is answered (second 0xFC or 0xEC)
function helpers.isPaidOnAnswer(type)
	return type == constants.OfferTypes.OFFER_TYPE_WORLD_TRANSFER or type == constants.OfferTypes.OFFER_TYPE_MAIN_CHARACTER_CHANGE or type == constants.OfferTypes.OFFER_TYPE_HIRELING_NAMECHANGE
end

-- True while the buy packet only opens the dialog of the offer (0xE1): nothing is bought yet
local dialogTypes = {
	[constants.OfferTypes.OFFER_TYPE_NAMECHANGE] = 1,
	[constants.OfferTypes.OFFER_TYPE_WORLD_TRANSFER] = 2,
	[constants.OfferTypes.OFFER_TYPE_HIRELING] = 3,
	[constants.OfferTypes.OFFER_TYPE_MAIN_CHARACTER_CHANGE] = 4,
}
function helpers.isAskingForDialog(offerType, productType)
	return dialogTypes[offerType] ~= nil and dialogTypes[offerType] ~= productType
end

return helpers
