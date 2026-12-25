local senders = require("gamestore.senders")
local taskboard = require("gamestore.taskboard")
local purchases = {}

local sendStorePurchaseSuccessful = senders.sendStorePurchaseSuccessful
local sendRequestPurchaseData = senders.sendRequestPurchaseData
local sendUpdatedStoreBalances = senders.sendUpdatedStoreBalances
local sendHirelingNameChange = senders.sendHirelingNameChange
local sendStoreError = senders.sendStoreError

-- Purchases waiting for the answer of a dialog (0xE1 types 2 and 4 answered by 0xFC, 0xDB answered by 0xEC),
-- by player id. They are paid only when the answer arrives.
local pendingPurchases = {}

local function setPendingPurchase(player, pending)
	pendingPurchases[player:getId()] = pending
end

local function getPendingPurchase(player)
	return pendingPurchases[player:getId()]
end

local function clearPendingPurchase(player)
	pendingPurchases[player:getId()] = nil
end

-- the price of a configured offer, in the currency of the button that was clicked
local function payOffer(player, offer, desc, payWithTokens)
	if payWithTokens then
		return player:makeCosmeticTokenTransaction(offer, GameStore.getOfferPrice(offer), desc)
	end
	return player:makeCoinTransaction(offer, desc)
end

local function failPending(player, message)
	clearPendingPurchase(player)
	addPlayerEvent(sendStoreError, 250, player:getId(), GameStore.StoreErrors.STORE_ERROR_PURCHASE, message)
end

-- price: the one when the purchase began; true when a sale ended while its dialog was open
local function hasPriceRisen(offer, price)
	return GameStore.getOfferPrice(offer) > price
end

local function processItemPurchase(player, offerId, offerCount, movable, setOwner)
	local canReceive, errorMsg = player:canReceiveStoreItems(offerId, offerCount)
	if not canReceive then
		return error({ code = 0, message = errorMsg })
	end

	local inbox = player:getStoreInbox()
	local batchUpdate
	if inbox then
		batchUpdate = BatchUpdate(player)
		batchUpdate:add(inbox)
	end

	for t = 1, offerCount do
		player:addItemStoreInbox(offerId, 1, movable, setOwner)
	end

	if batchUpdate then
		batchUpdate:delete()
	end
end

local function processChargesPurchase(player, offerId, name, charges, movable, setOwner)
	local canReceive, errorMsg = player:canReceiveStoreItems(offerId, 1)
	if not canReceive then
		return error({ code = 0, message = errorMsg })
	end

	player:addItemStoreInbox(offerId, charges, movable, setOwner)
end

local function processSingleBlessingPurchase(player, blessId, count)
	player:addBlessing(blessId, count, Blessings.HistoryType.STORE)
end

-- Death Redemption: gives back the experience, magic level and skill progress that all 7 regular blessings would
-- have saved on the most recent death (saved by Player::death in the "death-redemption" kv scope).
local function processDeathRedemptionPurchase(player)
	if not player:canUseDeathRedemption() then
		error({ code = 1, message = "There is no recent death that can be redeemed." }) -- ASSUMED(15.40)
	end

	local redemption = player:kv():scoped("death-redemption")
	redemption:set("used", 1)
	-- the progress is given back as it was lost, without experience or skill rates
	DeathRedemptionRestoring = DeathRedemptionRestoring or {}
	DeathRedemptionRestoring[player:getId()] = true
	local ok, err = pcall(function()
		local experience = math.floor(redemption:get("experience") or 0)
		if experience > 0 then
			player:addExperience(experience, false)
		end
		local mana = math.floor(redemption:get("mana") or 0)
		if mana > 0 then
			player:addManaSpent(mana)
		end
		for skill = SKILL_FIST, SKILL_FISHING do
			local tries = math.floor(redemption:get("skill" .. skill) or 0)
			if tries > 0 then
				player:addSkillTries(skill, tries)
			end
		end
	end)
	DeathRedemptionRestoring[player:getId()] = nil
	if not ok then
		error(err)
	end
	player:addBlessingHistory(Blessings.HistoryType.REDEMPTION)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "The penalty of your most recent death has been reduced.") -- ASSUMED(15.40)
end

local function processAllBlessingsPurchase(player, count)
	local twistOfFateCount = player:getBlessingCount(1)

	if twistOfFateCount == 0 then
		player:addBlessing(1, count, Blessings.HistoryType.STORE)
	elseif twistOfFateCount > 0 and twistOfFateCount < 5 then
		player:addBlessing(1, 5 - twistOfFateCount, Blessings.HistoryType.STORE)
	end

	for i = 2, 8 do
		local currentCount = player:getBlessingCount(i)
		if currentCount < 5 then
			player:addBlessing(i, math.min(count, 5 - currentCount), Blessings.HistoryType.STORE)
		end
	end
end

local function processInstantRewardAccess(player, offerCount)
	local limit = GameStore.ItemLimit.INSTANT_REWARD_ACCESS
	if player:getCollectionTokens() + offerCount >= limit + 1 then
		return error({ code = 1, message = "You cannot own more than " .. limit .. " reward tokens." })
	end
	player:setCollectionTokens(player:getCollectionTokens() + offerCount)
end

local function processCharmsPurchase(player)
	player:charmExpansion(true)
end

local function processPremiumPurchase(player, offerId)
	player:addPremiumDays(offerId - 3000)
	if configManager.getBoolean(configKeys.VIP_SYSTEM_ENABLED) then
		player:onAddVip(offerId - 3000)
	end
end

local function processStackablePurchase(player, offerId, offerCount, offerName, movable, setOwner)
	local canReceive, errorMsg = player:canReceiveStoreItems(offerId, offerCount)
	if not canReceive then
		return error({ code = 0, message = errorMsg })
	end

	local iType = ItemType(offerId)
	if not iType then
		return nil
	end

	local inbox = player:getStoreInbox()
	if inbox then
		local batchUpdate = BatchUpdate(player)
		batchUpdate:add(inbox)

		local stackSize = iType:getStackSize()
		local remainingCount = offerCount
		while remainingCount > 0 do
			local countToAdd = math.min(remainingCount, stackSize)
			local inboxItem = inbox:addItem(offerId, countToAdd)
			if inboxItem then
				if not movable then
					inboxItem:setAttribute(ITEM_ATTRIBUTE_STORE, systemTime())
				end
			else
				batchUpdate:delete()
				return error({ code = 0, message = "Error adding item to store inbox." })
			end
			remainingCount = remainingCount - countToAdd
		end

		batchUpdate:delete()
	end
end

local function processHouseRelatedPurchase(player, offer)
	local function isCaskItem(itemId)
		return (itemId >= ITEM_HEALTH_CASK_START and itemId <= ITEM_HEALTH_CASK_END) or (itemId >= ITEM_MANA_CASK_START and itemId <= ITEM_MANA_CASK_END) or (itemId >= ITEM_SPIRIT_CASK_START and itemId <= ITEM_SPIRIT_CASK_END)
	end

	local itemIds = offer.itemtype
	if type(itemIds) ~= "table" then
		itemIds = { itemIds }
	end

	local canReceive, errorMsg = player:canReceiveStoreItems(#itemIds)
	if not canReceive then
		return error({ code = 0, message = errorMsg })
	end

	local inbox = player:getStoreInbox()
	if inbox then
		local batchUpdate = BatchUpdate(player)
		batchUpdate:add(inbox)

		for _, itemId in ipairs(itemIds) do
			if isCaskItem(itemId) then
				local decoKit = inbox:addItem(ITEM_DECORATION_KIT, 1)
				if decoKit then
					decoKit:setAttribute(ITEM_ATTRIBUTE_DESCRIPTION, "You bought this item in the Store.\nUnwrap it in your own house to create a <" .. ItemType(itemId):getName() .. ">.")
					decoKit:setCustomAttribute("unWrapId", itemId)
					decoKit:setAttribute(ITEM_ATTRIBUTE_DATE, offer.count)

					if not offer.movable then
						decoKit:setAttribute(ITEM_ATTRIBUTE_STORE, systemTime())
					end
				end
			else
				for i = 1, offer.count do
					local decoKit = inbox:addItem(ITEM_DECORATION_KIT, 1)
					if decoKit then
						decoKit:setAttribute(ITEM_ATTRIBUTE_DESCRIPTION, "You bought this item in the Store.\nUnwrap it in your own house to create a <" .. ItemType(itemId):getName() .. ">.")
						decoKit:setCustomAttribute("unWrapId", itemId)

						if not offer.movable then
							decoKit:setAttribute(ITEM_ATTRIBUTE_STORE, systemTime())
						end
					end
				end
			end
		end

		batchUpdate:delete()
	end
end

local function processOutfitPurchase(player, offerSexIdTable, addon)
	local looktype
	local _addon = addon and addon or 0

	if player:getSex() == PLAYERSEX_MALE then
		looktype = offerSexIdTable.male
	elseif player:getSex() == PLAYERSEX_FEMALE then
		looktype = offerSexIdTable.female
	end

	if not looktype then
		return error({ code = 0, message = "This outfit seems not to suit your sex, we are sorry for that!" })
	elseif (not player:hasOutfit(looktype, 0)) and (_addon == 1 or _addon == 2) then
		return error({ code = 0, message = "You must own the outfit before you can buy its addon." })
	elseif player:hasOutfit(looktype, _addon) then
		return error({ code = 0, message = "You already own this outfit." })
	else
		if not player:addOutfitAddon(looktype, _addon) or not player:hasOutfit(looktype, _addon) then
			error({ code = 0, message = "There has been an issue with your outfit purchase. Your purchase has been cancelled." })
		else
			player:addOutfitAddon(offerSexIdTable.male, _addon)
			player:addOutfitAddon(offerSexIdTable.female, _addon)
		end
	end
end

local function processMountPurchase(player, offerId)
	if player:hasMount(offerId) then
		return error({ code = 0, message = "You already own this mount." })
	end

	player:addMount(offerId)
end

-- Bundle: canBuyOffer already refused it when one of the products cannot be received, so that nothing is delivered
-- in part; here the room in the Store inbox and the capacity are checked for all the products together.
local function processBundlePurchase(player, bundle)
	local types = GameStore.OfferTypes
	local slots, weight = 0, 0
	for _, product in ipairs(bundle.products) do
		local offer = product.offer
		if offer.type == types.OFFER_TYPE_HOUSE then
			local kits = (type(offer.itemtype) == "table" and #offer.itemtype or 1) * (offer.count or 1)
			slots = slots + kits
			weight = weight + ItemType(ITEM_DECORATION_KIT):getWeight(1) * kits
		elseif offer.type == types.OFFER_TYPE_STACKABLE then
			local itemType = ItemType(offer.itemtype)
			slots = slots + math.ceil(offer.count / itemType:getStackSize())
			weight = weight + itemType:getWeight(offer.count)
		elseif offer.type == types.OFFER_TYPE_CHARGES then
			slots = slots + 1
			weight = weight + ItemType(offer.itemtype):getWeight(1)
		end
	end
	if slots > 0 then
		local inbox = player:getStoreInbox()
		if not inbox then
			return error({ code = 0, message = "No store inbox found." })
		end
		local free = inbox:getMaxCapacity() - #inbox:getItems(true)
		if slots > free then
			return error({ code = 0, message = string.format("Not enough free slots in your store inbox. You need %d more slot(s).", slots - free) })
		end
		if player:getFreeCapacity() < weight then
			return error({ code = 0, message = "Please make sure you have enough free capacity to hold these items." })
		end
	end

	for _, product in ipairs(bundle.products) do
		local offer = product.offer
		if offer.type == types.OFFER_TYPE_OUTFIT then
			processOutfitPurchase(player, offer.sexId, offer.addon)
		elseif offer.type == types.OFFER_TYPE_MOUNT then
			processMountPurchase(player, offer.id)
		elseif offer.type == types.OFFER_TYPE_HOUSE then
			processHouseRelatedPurchase(player, offer)
		elseif offer.type == types.OFFER_TYPE_STACKABLE then
			processStackablePurchase(player, offer.itemtype, offer.count, offer.name, offer.movable, offer.setOwner)
		elseif offer.type == types.OFFER_TYPE_CHARGES then
			processChargesPurchase(player, offer.itemtype, offer.name, offer.charges, offer.movable, offer.setOwner)
		elseif offer.type == types.OFFER_TYPE_PREYBONUS then
			player:addPreyCards(offer.count)
		else
			error({ code = 0, message = "This offer is unavailable [3]" })
		end
	end
end

local function processNameChangePurchase(player, offer, productType, newName, payWithTokens)
	if productType == GameStore.ClientOfferTypes.CLIENT_STORE_OFFER_NAMECHANGE then
		local tile = Tile(player:getPosition())
		if tile then
			if not tile:hasFlag(TILESTATE_PROTECTIONZONE) then
				return error({ code = 1, message = "You can change name only in Protection Zone." })
			end
		end

		newName = newName:lower():trim():gsub("(%l)(%w*)", function(a, b)
			return string.upper(a) .. b
		end)

		local normalizedName = Game.getNormalizedPlayerName(newName, true)
		if normalizedName then
			return error({ code = 1, message = "This name is already used, please try again!" })
		end

		local result = GameStore.canChangeToName(newName)
		if not result.ability then
			return error({ code = 1, message = result.reason })
		end

		local namelockReason = player:kv():get("namelock")
		local message
		if not namelockReason then
			if not payOffer(player, offer, nil, payWithTokens) then
				return error({ code = 1, message = "Purchase transaction error" })
			end
			message = string.format("You have purchased %s for %d %s.", offer.name, GameStore.getOfferPrice(offer), payWithTokens and "Cosmetic Tokens" or "coins")
		else
			message = "Your character has been renamed successfully."
		end
		addPlayerEvent(sendStorePurchaseSuccessful, 500, player:getId(), message)

		player:changeName(newName)
	else
		return addPlayerEvent(sendRequestPurchaseData, 250, player:getId(), offer.id, GameStore.ClientOfferTypes.CLIENT_STORE_OFFER_NAMECHANGE, { payWithTokens = payWithTokens })
	end
end

local function processSexChangePurchase(player)
	player:toggleSex()
end

local function processExpBoostPurchase(player)
	local currentXpBoostTime = player:getXpBoostTime()
	player:setXpBoostPercent(50)
	player:setXpBoostTime(currentXpBoostTime + 3600)
end

local function processPreyThirdSlot(player)
	if player:preyThirdSlot() then
		return error({ code = 1, message = "You already have unlocked all prey slots." })
	end
	player:preyThirdSlot(true)
end

local function processWeeklyTaskExpansion(player)
	local unlocked, reason = taskboard.unlockWeeklyExpansion(player)
	if not unlocked then
		return error({ code = 1, message = reason or "Permanent Weekly Task Expansion is unavailable." })
	end
end

local function processPreyBonusReroll(player, offerCount)
	local limit = GameStore.ItemLimit.PREY_WILDCARD
	if player:getPreyCards() + offerCount >= limit + 1 then
		return error({ code = 1, message = "You cannot own more than " .. limit .. " prey wildcards." })
	end
	player:addPreyCards(offerCount)
end

local function processTempleTeleportPurchase(player)
	local inPz = player:getTile():hasFlag(TILESTATE_PROTECTIONZONE)
	local inFight = player:isPzLocked() or player:getCondition(CONDITION_INFIGHT, CONDITIONID_DEFAULT)
	if not inPz and inFight then
		return error({ code = 0, message = "You can't use temple teleport in fight!" })
	end

	player:teleportTo(player:getTown():getTemplePosition())
	player:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have been teleported to your hometown.")
end

local function processHirelingPurchase(player, offer, productType, hirelingName, chosenSex, payWithTokens)
	if player:getClient().version < 1200 then
		return error({ code = 1, message = "You cannot buy hirelings on client 10, please relog on client 12 and try again." })
	end

	if productType == GameStore.ClientOfferTypes.CLIENT_STORE_OFFER_HIRELING then
		local result = GameStore.canUseHirelingName(hirelingName)
		if not result.ability then
			return error({ code = 1, message = result.reason })
		end

		hirelingName = hirelingName:lower():gsub("(%l)(%w*)", function(a, b)
			return string.upper(a) .. b
		end)

		local hireling = player:addNewHireling(hirelingName, chosenSex)
		if not hireling then
			return error({ code = 1, message = "Error delivering your hireling lamp, try again later." })
		end

		payOffer(player, offer, hirelingName, payWithTokens)
		local message = "You have successfully bought " .. hirelingName
		player:createTransactionSummary(offer.type, 1)
		return addPlayerEvent(sendStorePurchaseSuccessful, 650, player:getId(), message)
		-- If not, we ask him to do!
	else
		if player:getHirelingsCount() >= GameStore.ItemLimit.HIRELING then
			return error({ code = 1, message = "You cannot have more than " .. GameStore.ItemLimit.HIRELING .. " hirelings." })
		end
		return addPlayerEvent(sendRequestPurchaseData, 250, player:getId(), offer.id, GameStore.ClientOfferTypes.CLIENT_STORE_OFFER_HIRELING, { payWithTokens = payWithTokens })
	end
end

-- Hireling Helpers
local function HandleHirelingNameChange(playerId, offer, price, newHirelingName)
	local player = Player(playerId)
	if not player then
		return
	end

	local functionCallback = function(playerIdInFunction, data, hireling)
		local playerInFunction = Player(playerIdInFunction)
		if not playerInFunction then
			return
		end

		if not hireling then
			return playerInFunction:showInfoModal("Error", "Your must select a hireling.")
		end

		if hireling.active > 0 then
			return playerInFunction:showInfoModal("Error", "Your hireling must be inside his/her lamp.")
		end

		if hasPriceRisen(data.offer, data.price) then
			return playerInFunction:showInfoModal("Error", GameStore.SALE_ENDED_MESSAGE)
		end

		local oldName = hireling.name
		hireling.name = data.newHirelingName

		if not playerInFunction:makeCoinTransaction(data.offer, oldName .. " to " .. hireling.name) then
			return playerInFunction:showInfoModal("Error", "Transaction error")
		end

		local lamp = playerInFunction:findHirelingLamp(hireling:getId())
		if lamp then
			lamp:setAttribute(ITEM_ATTRIBUTE_DESCRIPTION, "This mysterious lamp summons your very own personal hireling.\nThis item cannot be traded.\nThis magic lamp is the home of " .. hireling:getName() .. ".")
		end
		logger.debug("{} has been renamed to {}", oldName, hireling.name)
		sendUpdatedStoreBalances(playerIdInFunction)
	end

	player:sendHirelingSelectionModal("Choose a Hireling", "Select a hireling below", functionCallback, { offer = offer, price = price, newHirelingName = newHirelingName })
end

local function processHirelingChangeNamePurchase(player, offer, productType, newHirelingName)
	if player:getClient().version < 1200 then
		return error({
			code = 1,
			message = "You cannot buy hireling change name on client 10, please relog on client 12 and try again.",
		})
	end

	if productType == GameStore.ClientOfferTypes.CLIENT_STORE_OFFER_NAMECHANGE then
		local result = GameStore.canUseHirelingName(newHirelingName)
		if not result.ability then
			return error({ code = 1, message = result.reason })
		end

		newHirelingName = newHirelingName:lower():gsub("(%l)(%w*)", function(a, b)
			return string.upper(a) .. b
		end)

		local message = "Close the store window to select which hireling should be renamed to " .. newHirelingName
		local playerId = player:getId()
		addPlayerEvent(sendStorePurchaseSuccessful, 200, playerId, message)
		addPlayerEvent(HandleHirelingNameChange, 550, playerId, offer, GameStore.getOfferPrice(offer), newHirelingName)
	else
		-- 15.40: the hireling is chosen first, then 0xDB asks the client for the name and 0xEC brings it back
		if player:getHirelingsCount() <= 0 then
			return error({ code = 1, message = "You need to have a hireling." })
		end

		local askName = function(playerIdInFunction, data, hireling)
			local playerInFunction = Player(playerIdInFunction)
			if not playerInFunction then
				return
			end
			-- the client keeps "Processing purchase" open until the Store answers: a cancelled choice or a hireling
			-- out of the lamp is answered with 0xE0, which closes it
			if not hireling then
				return addPlayerEvent(sendStoreError, 100, playerIdInFunction, GameStore.StoreErrors.STORE_ERROR_PURCHASE, "Your must select a hireling.")
			end
			if hireling.active > 0 then
				return addPlayerEvent(sendStoreError, 100, playerIdInFunction, GameStore.StoreErrors.STORE_ERROR_PURCHASE, "Your hireling must be inside his/her lamp.")
			end
			setPendingPurchase(playerInFunction, { kind = "hirelingName", offerId = data.offer.id, price = data.price, hirelingId = hireling:getId() })
			sendHirelingNameChange(playerIdInFunction, data.offer.id, hireling:getId())
		end

		local data = { offer = offer, price = GameStore.getOfferPrice(offer) }
		local hirelings = player:getHirelings()
		if #hirelings == 1 then
			return addPlayerEvent(askName, 250, player:getId(), data, hirelings[1])
		end
		player:sendHirelingSelectionModal("Choose a Hireling", "Select a hireling below", askName, data)
	end
end

-- 0xEC SETHIRELINGNAME (name, offer, hireling) after the 0xDB of processHirelingChangeNamePurchase
local function concludeHirelingNameChange(player, newHirelingName, offerId, hirelingId)
	local pending = getPendingPurchase(player)
	if not pending or pending.kind ~= "hirelingName" or pending.offerId ~= offerId or pending.hirelingId ~= hirelingId then
		return false
	end
	clearPendingPurchase(player)

	local offer = GameStore.getOfferById(offerId)
	local hireling = getHirelingById(hirelingId)
	if not offer or not hireling or hireling:getOwnerId() ~= player:getGuid() then
		return failPending(player, "Your must select a hireling.")
	end
	if hireling.active > 0 then
		return failPending(player, "Your hireling must be inside his/her lamp.")
	end

	local result = GameStore.canUseHirelingName(newHirelingName)
	if not result.ability then
		return failPending(player, result.reason)
	end
	newHirelingName = newHirelingName:lower():gsub("(%l)(%w*)", function(a, b)
		return string.upper(a) .. b
	end)

	if hasPriceRisen(offer, pending.price) then
		return failPending(player, GameStore.SALE_ENDED_MESSAGE)
	end

	local oldName = hireling.name
	if not player:makeCoinTransaction(offer, oldName .. " to " .. newHirelingName) then
		return failPending(player, "You don't have enough coins. Your purchase has been cancelled.")
	end
	hireling.name = newHirelingName

	local lamp = player:findHirelingLamp(hireling:getId())
	if lamp then
		lamp:setAttribute(ITEM_ATTRIBUTE_DESCRIPTION, "This mysterious lamp summons your very own personal hireling.\nThis item cannot be traded.\nThis magic lamp is the home of " .. hireling:getName() .. ".")
	end
	sendUpdatedStoreBalances(player:getId())
	addPlayerEvent(sendStorePurchaseSuccessful, 250, player:getId(), string.format("Your hireling %s is now called %s.", oldName, newHirelingName))
	return true
end

local function HandleHirelingSexChange(playerId, offer, price)
	local player = Player(playerId)
	if not player then
		return
	end

	local functionCallback = function(playerIdInFunction, data, hireling)
		local playerInFunction = Player(playerIdInFunction)
		if not playerInFunction then
			return
		end

		if not hireling then
			return playerInFunction:showInfoModal("Error", "Your must select a hireling.")
		end

		if hireling.active > 0 then
			return playerInFunction:showInfoModal("Error", "Your hireling must be inside his/her lamp.")
		end

		if hasPriceRisen(data.offer, data.price) then
			return playerInFunction:showInfoModal("Error", GameStore.SALE_ENDED_MESSAGE)
		end

		if not playerInFunction:makeCoinTransaction(data.offer, hireling:getName()) then
			return playerInFunction:showInfoModal("Error", "Transaction error")
		end

		local changeTo, sexString, lookType
		if hireling.sex == HIRELING_SEX.FEMALE then
			changeTo = HIRELING_SEX.MALE
			sexString = "male"
			lookType = HIRELING_OUTFIT_DEFAULT.male
		else
			changeTo = HIRELING_SEX.FEMALE
			sexString = "female"
			lookType = HIRELING_OUTFIT_DEFAULT.female
		end

		hireling.sex = changeTo
		hireling.looktype = lookType

		logger.debug("{} sex was changed to {}", hireling:getName(), sexString)
		sendUpdatedStoreBalances(playerIdInFunction)
	end

	player:sendHirelingSelectionModal("Choose a Hireling", "Select a hireling below", functionCallback, { offer = offer, price = price })
end

local function processHirelingChangeSexPurchase(player, offer)
	if player:getClient().version < 1200 then
		return error({
			code = 1,
			message = "You cannot buy hireling change sex on client 10, please relog on client 12 and try again.",
		})
	end

	local message = "Close the store window to select which hireling should have the sex changed."
	local playerId = player:getId()
	addPlayerEvent(sendStorePurchaseSuccessful, 200, playerId, message)
	addPlayerEvent(HandleHirelingSexChange, 550, playerId, offer, GameStore.getOfferPrice(offer))
end

local function processHirelingSkillPurchase(player, offer)
	if player:getClient().version < 1200 then
		return error({
			code = 1,
			message = "You cannot buy hireling skill on client 10, please relog on client 12 and try again.",
		})
	end

	player:getPosition():sendMagicEffect(CONST_ME_MAGIC_BLUE)
	player:enableHirelingSkill(GetHirelingSkillNameById(offer.id))
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "A new hireling skill has been added to all your hirelings")
end

local function processHirelingOutfitPurchase(player, offer)
	if player:getClient().version < 1200 then
		return error({
			code = 1,
			message = "You cannot buy hireling outfit on client 10, please relog on client 12 and try again.",
		})
	end

	local outfitName = GetHirelingOutfitNameById(offer.id)
	logger.debug("Processing hireling outfit purchase name {}", outfitName)
	player:getPosition():sendMagicEffect(CONST_ME_MAGIC_GREEN)
	player:enableHirelingOutfit(outfitName)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "A new hireling outfit has been added to all your hirelings")
end

-- Character World Transfer (0xE1 type 2). What stops the character, in the order of the packet: red skull, black skull,
-- guild leader, house owner, Tibia Coin offers in the Market.
local function getWorldTransferHindrances(player)
	local guild = player:getGuild()
	local isGuildLeader = guild ~= nil and player:getGuildLevel() == 3

	local ownsHouse = false
	for _, house in ipairs(Game.getHouses()) do
		if house:getOwnerGuid() == player:getGuid() then
			ownsHouse = true
			break
		end
	end

	local hasCoinOffers = false
	local resultId = db.storeQuery("SELECT `id` FROM `market_offers` WHERE `player_id` = " .. player:getGuid() .. " AND `itemtype` = " .. ITEM_STORE_COIN .. " LIMIT 1")
	if resultId then
		hasCoinOffers = true
		Result.free(resultId)
	end

	local skull = player:getSkull()
	return {
		skull == SKULL_RED,
		skull == SKULL_BLACK,
		isGuildLeader,
		ownsHouse,
		hasCoinOffers,
	}
end

local concludeWorldTransfer, concludeMainCharacterChange

local function processWorldTransferPurchase(player, offer, productType, worldName, payWithTokens)
	if productType == GameStore.PurchaseDataTypes.WORLD_TRANSFER then
		return concludeWorldTransfer(player, offer, worldName or "")
	end

	-- This server runs a single game world: no world to move to, so the list goes empty and the dialog shows
	-- characterworldtransfer_missing_world_explanation. ASSUMED(15.40): the server only lists target worlds.
	local data = {
		express = offer.express == true,
		worlds = {},
		hindrances = getWorldTransferHindrances(player),
		payWithTokens = payWithTokens,
	}
	setPendingPurchase(player, { kind = "worldTransfer", offerId = offer.id, worlds = data.worlds })
	addPlayerEvent(sendRequestPurchaseData, 250, player:getId(), offer.id, GameStore.PurchaseDataTypes.WORLD_TRANSFER, data)
end

concludeWorldTransfer = function(player, offer, worldName)
	local pending = getPendingPurchase(player)
	if not pending or pending.kind ~= "worldTransfer" or pending.offerId ~= offer.id then
		return failPending(player, "Something went wrong. Your purchase has been cancelled.")
	end
	clearPendingPurchase(player)
	for _, hindered in ipairs(getWorldTransferHindrances(player)) do
		if hindered then
			return failPending(player, "You cannot move this character to another game world.")
		end
	end
	for _, world in ipairs(pending.worlds or {}) do
		if world.name == worldName then
			-- no transfer between servers exists here: nothing is charged
			logger.warn("[concludeWorldTransfer] - {} asked a transfer to {}, which is not supported", player:getName(), worldName)
			break
		end
	end
	return failPending(player, "This game world is not available.")
end

-- character_options (player_id, account_id, main, ...) is created by the website; the login web reads "main" as
-- ismaincharacter. Nothing is written when the table or the column is missing.
local function hasMainCharacterColumn()
	local resultId = db.storeQuery("SELECT `COLUMN_NAME` FROM `information_schema`.`COLUMNS` WHERE `TABLE_SCHEMA` = DATABASE() AND `TABLE_NAME` = 'character_options' AND `COLUMN_NAME` = 'main'")
	if not resultId then
		return false
	end
	Result.free(resultId)
	return true
end

-- Main Character Change (0xE1 type 4): the other characters of the account, without the current main one
local function getMainCharacterCandidates(player)
	local accountId = player:getAccountId()
	local mainId = 0
	local resultId = db.storeQuery("SELECT `player_id` FROM `character_options` WHERE `account_id` = " .. accountId .. " AND `main` = 1 LIMIT 1")
	if resultId then
		mainId = Result.getNumber(resultId, "player_id")
		Result.free(resultId)
	end

	local worldName = configManager.getString(configKeys.SERVER_NAME)
	local characters = {}
	resultId = db.storeQuery("SELECT `id`, `name`, `vocation`, `level` FROM `players` WHERE `account_id` = " .. accountId .. " AND `deletion` = 0 ORDER BY `name`")
	if resultId then
		repeat
			local id = Result.getNumber(resultId, "id")
			if id ~= mainId then
				local vocation = Vocation(Result.getNumber(resultId, "vocation"))
				characters[#characters + 1] = {
					id = id,
					name = Result.getString(resultId, "name"),
					world = worldName,
					vocation = vocation and vocation:getName() or "",
					level = Result.getNumber(resultId, "level"),
				}
			end
		until not Result.next(resultId)
		Result.free(resultId)
	end
	return characters
end

local function processMainCharacterChangePurchase(player, offer, productType, characterName, payWithTokens)
	if productType == GameStore.PurchaseDataTypes.MAIN_CHARACTER_CHANGE then
		return concludeMainCharacterChange(player, offer, characterName or "", payWithTokens)
	end
	if not hasMainCharacterColumn() then
		return error({ code = 1, message = "The main character cannot be changed on this server." })
	end
	local characters = getMainCharacterCandidates(player)
	setPendingPurchase(player, { kind = "mainCharacter", offerId = offer.id, price = GameStore.getOfferPrice(offer), characters = characters })
	addPlayerEvent(sendRequestPurchaseData, 250, player:getId(), offer.id, GameStore.PurchaseDataTypes.MAIN_CHARACTER_CHANGE, { characters = characters, payWithTokens = payWithTokens })
end

concludeMainCharacterChange = function(player, offer, characterName, payWithTokens)
	local pending = getPendingPurchase(player)
	if not pending or pending.kind ~= "mainCharacter" or pending.offerId ~= offer.id then
		return failPending(player, "Something went wrong. Your purchase has been cancelled.")
	end
	clearPendingPurchase(player)
	local chosen
	for _, character in ipairs(pending.characters or {}) do
		if character.name:lower() == characterName:lower() then
			chosen = character
			break
		end
	end
	if not chosen then
		return failPending(player, "You cannot choose this character as your main character.")
	end
	if not hasMainCharacterColumn() then
		return failPending(player, "The main character cannot be changed on this server.")
	end
	if hasPriceRisen(offer, pending.price) then
		return failPending(player, GameStore.SALE_ENDED_MESSAGE)
	end
	if not payOffer(player, offer, chosen.name, payWithTokens) then
		return failPending(player, "You don't have enough coins. Your purchase has been cancelled.")
	end

	local accountId = player:getAccountId()
	db.query("UPDATE `character_options` SET `main` = 0 WHERE `account_id` = " .. accountId .. " AND `player_id` <> " .. chosen.id)
	db.query("INSERT INTO `character_options` (`player_id`, `account_id`, `main`) VALUES (" .. chosen.id .. ", " .. accountId .. ", 1) ON DUPLICATE KEY UPDATE `main` = 1, `account_id` = " .. accountId)

	sendUpdatedStoreBalances(player:getId())
	addPlayerEvent(sendStorePurchaseSuccessful, 250, player:getId(), string.format("%s is now your main character.", chosen.name))
	return true
end

purchases.processItemPurchase = processItemPurchase
purchases.processChargesPurchase = processChargesPurchase
purchases.processSingleBlessingPurchase = processSingleBlessingPurchase
purchases.processAllBlessingsPurchase = processAllBlessingsPurchase
purchases.processDeathRedemptionPurchase = processDeathRedemptionPurchase
purchases.processInstantRewardAccess = processInstantRewardAccess
purchases.processCharmsPurchase = processCharmsPurchase
purchases.processPremiumPurchase = processPremiumPurchase
purchases.processStackablePurchase = processStackablePurchase
purchases.processHouseRelatedPurchase = processHouseRelatedPurchase
purchases.processOutfitPurchase = processOutfitPurchase
purchases.processMountPurchase = processMountPurchase
purchases.processBundlePurchase = processBundlePurchase
purchases.processNameChangePurchase = processNameChangePurchase
purchases.processSexChangePurchase = processSexChangePurchase
purchases.processExpBoostPurchase = processExpBoostPurchase
purchases.processPreyThirdSlot = processPreyThirdSlot
purchases.processWeeklyTaskExpansion = processWeeklyTaskExpansion
purchases.processPreyBonusReroll = processPreyBonusReroll
purchases.processTempleTeleportPurchase = processTempleTeleportPurchase
purchases.processHirelingPurchase = processHirelingPurchase
purchases.processHirelingChangeNamePurchase = processHirelingChangeNamePurchase
purchases.processHirelingChangeSexPurchase = processHirelingChangeSexPurchase
purchases.processHirelingSkillPurchase = processHirelingSkillPurchase
purchases.processHirelingOutfitPurchase = processHirelingOutfitPurchase
purchases.processWorldTransferPurchase = processWorldTransferPurchase
purchases.processMainCharacterChangePurchase = processMainCharacterChangePurchase
purchases.concludeHirelingNameChange = concludeHirelingNameChange
purchases.clearPendingPurchase = clearPendingPurchase

return purchases
