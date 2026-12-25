--[[
Items have been updated so that if the offer type is not one of the types: OFFER_TYPE_OUTFIT, OFFER_TYPE_OUTFIT_ADDON,
OFFER_TYPE_MOUNT, OFFER_TYPE_NAMECHANGE, OFFER_TYPE_SEXCHANGE, OFFER_TYPE_PROMOTION, OFFER_TYPE_EXPBOOST,
OFFER_TYPE_PREYSLOT, OFFER_TYPE_PREYBONUS, OFFER_TYPE_TEMPLE, OFFER_TYPE_BLESSINGS, OFFER_TYPE_PREMIUM,
OFFER_TYPE_ALLBLESSINGS
]]

-- Parser
dofile(CORE_DIRECTORY .. "/modules/scripts/gamestore/init.lua")
-- Config

local GameStore = require("gamestore.constants")
require("gamestore.helpers")

HomeBanners = {
	images = { "home/banner_armouredarcher.png", "home/banner_podiumoftenacity.png" },
	-- the product that the click on each banner opens (same position as in images), by its name in the catalog;
	-- a missing or unknown name leaves the banner without a destination
	offers = { "Full Armoured Archer Outfit", "Podium of Tenacity" },
	delay = 10,
}

-- GameStore.SearchCategory = {
-- 	icons = {},
-- 	name = "Search Results",
-- 	rookgaard = true,
-- 	state = GameStore.States.STATE_NONE,
-- }

local catalogLoader = dofile(CORE_DIRECTORY .. "/modules/scripts/gamestore/catalog_loader.lua")
local catalogModules = dofile(CORE_DIRECTORY .. "/modules/scripts/gamestore/catalog/init.lua")
local catalogBasePath = CORE_DIRECTORY .. "/modules/scripts/gamestore/catalog/"

for index, moduleEntry in ipairs(catalogModules) do
	local category
	local moduleName
	local sourceName

	if type(moduleEntry) == "string" then
		moduleName = moduleEntry
		category = dofile(catalogBasePath .. moduleName .. ".lua")
		sourceName = moduleEntry
	elseif type(moduleEntry) == "table" then
		if moduleEntry.module then
			moduleName = moduleEntry.module
			category = dofile(catalogBasePath .. moduleName .. ".lua")
			sourceName = moduleEntry.source or moduleName
		else
			category = moduleEntry
			sourceName = moduleEntry.name or string.format("catalog[%d]", index)
		end
	else
		logger.error("Invalid catalog entry at position {}", index)
	end

	if moduleName ~= nil and type(moduleName) ~= "string" then
		logger.error("Invalid catalog module name at position {}", index)
	end

	catalogLoader.registerCategory(category, sourceName or moduleName)
end

GameStore.Categories = catalogLoader.getCategories()
-- the local GameStore is the table of constants.lua; the functions of the Store read the global one
_G.GameStore.Categories = GameStore.Categories

-- Each outfit must be uniquely identified to distinguish between addons.
-- Here we dynamically assign ids for outfits. These ids must be unique.
local runningId = 45000
for k, category in ipairs(GameStore.Categories) do
	if category.offers then
		for m, offer in ipairs(category.offers) do
			if not offer.id then
				if type(offer.count) == "table" then
					for i = 1, #offer.price do
						offer.id[i] = runningId
						runningId = runningId + 1
					end
				else
					offer.id = runningId
					runningId = runningId + 1
				end
			end
			if not offer.type then
				offer.type = GameStore.OfferTypes.OFFER_TYPE_NONE
			end
			if not offer.coinType then
				offer.coinType = GameStore.CoinType.Transferable
			end
		end
	end
end

-- Cosmetic Tokens pay the offers of the marked categories; of a product sold in more than one amount,
-- only the smallest one (as in the official Store)
for _, category in ipairs(GameStore.Categories) do
	if category.cosmeticTokens then
		local smallest = {}
		for _, offer in ipairs(category.offers) do
			local current = smallest[offer.name]
			if not current or (offer.count or 1) < (current.count or 1) then
				smallest[offer.name] = offer
			end
		end
		for _, offer in pairs(smallest) do
			offer.cosmeticTokens = true
		end
	end
end

-- Casks are bought only with transferable coins, never with the regular ones (official Store)
for _, category in ipairs(GameStore.Categories) do
	if category.transferableOnly then
		for _, offer in ipairs(category.offers) do
			offer.transferableOnly = true
		end
	end
end

-- The products of the bundles, now that every category is loaded
_G.GameStore.resolveBundles()
