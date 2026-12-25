return {
	icons = { "Category_ExtraServices.png" },
	name = "Extra Services",
	parent = "Extras",
	rookgaard = true,
	state = GameStore.States.STATE_NONE,
	offers = {
		{
			icons = { "Name_Change.png" },
			name = "Character Name Change",
			price = 250,
			id = 65002,
			description = "<i>Tired of your current character name? Purchase a new one!</i>\n\n{character}\n{info} relog required after purchase to finalise the name change",
			type = GameStore.OfferTypes.OFFER_TYPE_NAMECHANGE,
		},
		{
			icons = { "Sex_Change.png" },
			name = "Character Sex Change",
			price = 120,
			id = 65003,
			description = "<i>Turns your female character into a male one - or vice versa.</i>\n\n{character}\n{activated}\n{info} you will keep all outfits you have purchased or earned in quest",
			type = GameStore.OfferTypes.OFFER_TYPE_SEXCHANGE,
		},
		-- 15.40: bought through the dialogs that 0xE1 opens (CharacterWorldTransferDialog.qml type 2,
		-- MainCharacterChangeDialog.qml type 4) and paid when the dialog is answered. ASSUMED(15.40): prices.
		{
			icons = { "World_Transfer.png" },
			name = "Character World Transfer",
			price = 750,
			id = 65004,
			description = "<i>Move your character to another game world.</i>\n\n{character}\n{info} this server runs a single game world: no world is offered for a transfer",
			type = GameStore.OfferTypes.OFFER_TYPE_WORLD_TRANSFER,
		},
		{
			icons = { "Main_Character_Change.png" },
			name = "Main Character Change",
			price = 250,
			id = 65005,
			description = "<i>Choose another character of your account as your main character.</i>\n\n{character}",
			type = GameStore.OfferTypes.OFFER_TYPE_MAIN_CHARACTER_CHANGE,
		},
	},
}
