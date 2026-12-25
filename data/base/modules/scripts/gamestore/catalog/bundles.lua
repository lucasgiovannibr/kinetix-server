-- Bundles: one price for several products of the Store.
-- products: each entry points to an offer that is sold alone in another category, by its name (and count, when the
-- same name is sold in more than one amount). Supported types are listed in GameStore.BundleProductTypes.
--   offer = name in the catalog, count = amount of that offer, name = text of the row (default: name of the offer)
-- The offer itself carries the picture of its first product; our client draws the products together (up to four).
-- The pattern (outfit + mount + decoration) is the one of the official bundles; names, combinations and prices are ours.
return {
	icons = { "Category_Bundles.png" },
	name = "Bundles",
	rookgaard = true,
	state = GameStore.States.STATE_NEW,
	offers = {
		{
			icons = { "Category_NewProducts.png" },
			name = "Frost Bundle",
			price = 1500,
			group = "Cosmetics",
			products = {
				{ offer = "Full Frost Tracer Outfit" },
				{ offer = "Frostbringer" },
				{ offer = "Ice_Chandelier", name = "Ice Chandelier" },
			},
			description = "{character}\n{storeinbox}\n{info} the outfit and the mount are added to your character, the decoration is sent to your Store inbox\n{info} cannot be bought if you already own the outfit or the mount",
			type = GameStore.OfferTypes.OFFER_TYPE_BUNDLE,
			state = GameStore.States.STATE_NEW,
			home = true,
		},
		{
			icons = { "Category_NewProducts.png" },
			name = "Archer Bundle",
			price = 1200,
			basePrice = 1500,
			validUntil = 31, -- day of the month, or a date such as "2026-12-31"
			group = "Cosmetics",
			products = {
				{ offer = "Full Armoured Archer Outfit" },
				{ offer = "Armoured War Horse" },
				{ offer = "Podium of Tenacity" },
			},
			description = "{character}\n{storeinbox}\n{info} the outfit and the mount are added to your character, the decoration is sent to your Store inbox\n{info} cannot be bought if you already own the outfit or the mount",
			type = GameStore.OfferTypes.OFFER_TYPE_BUNDLE,
			state = GameStore.States.STATE_SALE,
			home = true,
		},
		{
			icons = { "Category_NewProducts.png" },
			name = "Hunting Supplies Bundle",
			price = 60,
			group = "Supplies",
			products = {
				{ offer = "Great Health Potion", count = 100 },
				{ offer = "Great Mana Potion", count = 100 },
				{ offer = "Prey Wildcard", count = 5 },
			},
			description = "{character}\n{storeinbox}\n{capacity}\n{info} the Prey Wildcards are added to your prey dialog",
			type = GameStore.OfferTypes.OFFER_TYPE_BUNDLE,
			state = GameStore.States.STATE_TIMED,
		},
		{
			icons = { "Category_NewProducts.png" },
			name = "Winter Bundle",
			price = 1800,
			group = "Cosmetics",
			products = {
				{ offer = "Full Winter Warden Outfit" },
				{ offer = "Glacier Vagabond" },
				{ offer = "Podium of Renown" },
				{ offer = "Ferumbras Snowman" },
			},
			description = "{character}\n{storeinbox}\n{info} the outfit and the mount are added to your character, the decorations are sent to your Store inbox\n{info} cannot be bought if you already own the outfit or the mount",
			type = GameStore.OfferTypes.OFFER_TYPE_BUNDLE,
		},
		{
			icons = { "Category_NewProducts.png" },
			name = "Potion Bundle",
			price = 25,
			group = "Supplies",
			products = {
				{ offer = "Great Health Potion", count = 100 },
				{ offer = "Great Mana Potion", count = 100 },
			},
			description = "{character}\n{storeinbox}\n{capacity}",
			type = GameStore.OfferTypes.OFFER_TYPE_BUNDLE,
		},
	},
}
