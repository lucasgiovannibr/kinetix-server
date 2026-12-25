return function(api)
	local wire = {}
	api.wire = wire

	local function sendResource(player, resource, value, wide)
		local client = type(player.getClient) == "function" and player:getClient() or nil
		if client and tonumber(client.version) and tonumber(client.version) < 1100 then
			return
		end
		local msg = NetworkMessage()
		msg:addByte(api.packet.resourceBalance)
		msg:addByte(resource)
		if wide then
			msg:addU64(math.max(0, tonumber(value) or 0))
		else
			msg:addU32(api.clampU32(value))
		end
		msg:sendToPlayer(player)
	end

	function wire.sendBalances(player, state)
		if not api.supportsOfficialTaskboard(player) then
			api.diagnostics.trace("send", "skipped balances for unsupported player='{}'", api.diagnostics.playerName(player))
			return
		end
		local taskPoints = type(player.getTaskHuntingPoints) == "function" and player:getTaskHuntingPoints() or 0
		api.diagnostics.trace("send", "balances player='{}' bountyPoints={} taskPoints={} soulseals={}", api.diagnostics.playerName(player), state.general.bountyPoints, taskPoints, state.general.soulseals)
		sendResource(player, api.resource.bountyPoints, state.general.bountyPoints, false)
		sendResource(player, api.resource.taskHuntingPoints, taskPoints, true)
		sendResource(player, api.resource.soulseals, state.general.soulseals, false)
		if api.supportsTaskboard1540(player) then
			-- 15.40 (client.exe 14066c630): both are read as s32
			sendResource(player, api.resource.rerollTokens, state.bounty.dailyRerolls, false)
			sendResource(player, api.resource.elitePoints, state.general.elitePoints, false)
		end
	end

	local function sendTaskFinished(player, eventType, raceId)
		if not api.supportsOfficialTaskboard(player) then
			return
		end
		local msg = NetworkMessage()
		msg:addByte(api.packet.serverClientEvent)
		msg:addByte(eventType)
		msg:addU16(api.clampU16(raceId))
		msg:sendToPlayer(player)
	end

	function wire.sendBountyTaskFinished(player, raceId)
		sendTaskFinished(player, api.clientEvent.bountyTaskFinished, raceId)
	end

	function wire.sendWeeklyTaskSpecificCreatureFinished(player, raceId)
		sendTaskFinished(player, api.clientEvent.weeklyTaskSpecificCreatureFinished, raceId)
	end

	function wire.sendWeeklyTaskAnyCreatureFinished(player)
		if not api.supportsOfficialTaskboard(player) then
			return
		end
		local msg = NetworkMessage()
		msg:addByte(api.packet.serverClientEvent)
		msg:addByte(api.clientEvent.simple)
		msg:addByte(api.simpleEvent.weeklyTaskAnyCreatureFinished)
		msg:sendToPlayer(player)
	end

	local function sendHeader(msg, window)
		msg:addByte(api.packet.serverTaskboard)
		msg:addByte(window)
	end

	local function recordCount(records, maximum)
		if type(records) ~= "table" then
			return 0
		end
		return math.min(#records, maximum)
	end

	-- "state|points|enabled|rerollLimit|promoBought|promoLimit|promoPrice|promoSoldOut|
	--  talismanPrice|talismanSoldOut|rerollPrice|rerollSoldOut|elite:points:dust,...|
	--  preferenceClearCost|preferenceUnlockBaseCost"
	-- The last two are not in the official protocol: without them the Preferred List would show
	-- fixed prices. New fields go at the end, so older clients keep reading the rest.
	function wire.sendElite(player, state)
		if api.supportsTaskboard1540(player) or not api.isOtClient(player) or type(player.sendExtendedOpcode) ~= "function" then
			return
		end
		local offers = api.rules.getEliteOffers(state)
		local premium = type(player.isPremium) == "function" and player:isPremium()
		local tasks = {}
		for index, task in ipairs(state.bounty.tasks) do
			local points = task.elite and task.elitePoints or 0
			tasks[index] = string.format("%d:%d:%d", task.elite and 1 or 0, points, premium and points or 0)
		end
		local function flag(value)
			return value and 1 or 0
		end
		player:sendExtendedOpcode(
			api.eliteOpcode,
			table.concat({
				"state",
				api.clampU32(state.general.elitePoints),
				flag(state.bounty.eliteEnabled),
				api.getRerollLimit(state),
				offers.promotion.bought,
				offers.promotion.limit,
				offers.promotion.price,
				flag(offers.promotion.soldOut),
				offers.talisman.price,
				flag(offers.talisman.soldOut),
				offers.rerollLimit.price,
				flag(offers.rerollLimit.soldOut),
				table.concat(tasks, ","),
				api.clampU32(api.config.bounty.preferenceClearCost),
				api.clampU32(api.config.bounty.preferenceUnlockBaseCost),
			}, "|")
		)
	end

	-- "<race ids of the Preferred List>|<race ids of the Soulpit>", separated by commas. The official packets carry no
	-- such list (the client shows every creature of its own data), so it goes apart and only to the OTClient.
	function wire.sendCreatureLists(player)
		if not api.isOtClient(player) or type(player.sendExtendedOpcode) ~= "function" then
			return
		end
		local preferred = table.concat(api.rules.getRollableRaceIds(), ",")
		local soulpit = table.concat(api.catalog.getSoulpitRaceIds(), ",")
		player:sendExtendedOpcode(api.creaturesOpcode, preferred .. "|" .. soulpit)
	end

	function wire.sendBounty(player, state)
		-- first, so the board is drawn with it
		wire.sendElite(player, state)
		local msg = NetworkMessage()
		sendHeader(msg, api.window.bounty)
		local taskCount = recordCount(state.bounty.tasks, 0xFF)
		msg:addByte(taskCount)
		local official1540 = api.supportsTaskboard1540(player)
		local premium = type(player.isPremium) == "function" and player:isPremium()
		for index = 1, taskCount do
			local task = state.bounty.tasks[index]
			msg:addByte(api.clampByte(index - 1))
			msg:addU16(api.clampU16(task.raceId))
			msg:addU16(api.clampU16(task.required))
			msg:addU32(api.clampU32(task.experience))
			local marker = task.marker
			if official1540 then
				-- 15.40 (client.exe 140594a70 and 1405c2ba0): u32 Elite experience, u16 bounty points, u16 kills, u8 state,
				-- u8 marker, bool Elite, u16 dust (premium only), bool escalated, bool Bestiary completed, u16 Elite Bounty Points
				local elitePoints = task.elite and task.elitePoints or 0
				-- second u32 = experience of the Elite task (the first one stays the normal reward)
				msg:addU32(api.clampU32(task.elite and task.experience or 0))
				msg:addU16(api.clampU16(task.bountyPoints))
				msg:addU16(api.clampU16(task.current))
				msg:addByte(api.clampByte(task.state))
				msg:addByte(api.clampByte(marker))
				msg:addByte(task.elite and 1 or 0)
				msg:addU16(api.clampU16(premium and elitePoints or 0))
				msg:addByte(task.escalated and 1 or 0)
				msg:addByte(player:isMonsterBestiaryUnlocked(task.raceId) and 1 or 0)
				msg:addU16(api.clampU16(elitePoints))
			else
				msg:addByte(api.clampByte(task.bountyPoints))
				msg:addU16(api.clampU16(task.current))
				msg:addByte(api.clampByte(task.state))
				-- The official record reserves this final byte for the task marker.
				-- Platinum is unknown to the official 15.25 client.
				if marker == api.taskKind.platinum and not api.isOtClient(player) then
					marker = api.taskKind.gold
				end
				msg:addByte(api.clampByte(marker))
			end
		end

		msg:addByte(api.clampByte(state.bounty.dailyRerolls))
		msg:addByte(api.clampByte(api.rules.getRerollState(state)))
		msg:addByte(api.clampByte(state.bounty.difficulty))
		if official1540 then
			-- 15.40: the header ends with the Elite option (bool); the Reroll Token limit closes the packet
			msg:addByte(state.bounty.eliteEnabled and 1 or 0)
		end
		local upgradeLevels = {
			state.upgrades.damage,
			state.upgrades.lifeLeech,
			state.upgrades.moreLoot,
			state.upgrades.doubleBestiary,
		}
		for _, level in ipairs(upgradeLevels) do
			local cost = api.getUpgradeCost(level)
			local canUpgrade = level < api.config.upgrades.maxLevel and state.general.bountyPoints >= cost
			msg:addU16(api.clampU16(level))
			msg:addByte(canUpgrade and 1 or 0)
			msg:addU16(cost)
		end

		local preferenceCount = recordCount(state.bounty.preferences, 0xFF)
		msg:addByte(preferenceCount)
		for index = 1, preferenceCount do
			local preference = state.bounty.preferences[index]
			msg:addByte(preference.unlocked and 1 or 0)
			msg:addU16(api.clampU16(preference.preferredRace))
			msg:addU16(api.clampU16(preference.unwantedRace))
		end
		if official1540 then
			msg:addByte(api.clampByte(api.getRerollLimit(state)))
		end
		api.diagnostics.trace("send", "window player='{}' opcode=0x{} window={} tasks={} preferences={}", api.diagnostics.playerName(player), api.diagnostics.hexByte(api.packet.serverTaskboard), api.window.bounty, taskCount, preferenceCount)
		msg:sendToPlayer(player)
		wire.sendBalances(player, state)
	end

	function wire.sendWeekly(player, state)
		local msg = NetworkMessage()
		sendHeader(msg, api.window.weekly)
		local anyCreature = state.weekly.anyCreature
		msg:addU16(api.clampU16(anyCreature.required))
		msg:addU16(api.clampU16(anyCreature.current))

		local killCount = recordCount(state.weekly.kills, 0xFF)
		msg:addByte(killCount)
		for index = 1, killCount do
			local task = state.weekly.kills[index]
			msg:addU16(api.clampU16(task.raceId))
			msg:addU16(api.clampU16(task.required))
			msg:addU16(api.clampU16(task.current))
			if api.supportsTaskboard1540(player) then
				-- 15.40 (client.exe 1405c4af0): the Bestiary entry of the creature is completed
				msg:addByte(player:isMonsterBestiaryUnlocked(task.raceId) and 1 or 0)
			end
		end

		local itemCount = recordCount(state.weekly.items, 0xFF)
		msg:addByte(itemCount)
		for index = 1, itemCount do
			local item = state.weekly.items[index]
			local current = item.current or 0
			if not item.completed then
				local _, _, total = api.rules.getWeeklyItemAvailability(player, item)
				current = math.min(item.required, total)
			end
			msg:addByte(api.clampByte(index - 1))
			msg:addU32(api.clampU32(item.itemId))
			msg:addU32(api.clampU32(item.required))
			msg:addU32(api.clampU32(current))
			msg:addByte(item.completed and 1 or 0)
		end

		msg:addByte(api.clampByte(state.weekly.difficulty))
		msg:addU32(api.clampU32(state.weekly.killExperience))
		msg:addU32(api.clampU32(state.weekly.itemExperience))
		msg:addByte(api.clampByte(state.weekly.killsCompleted))
		msg:addByte(api.clampByte(state.weekly.itemsCompleted))
		msg:addByte(state.weekly.selectionPending and 1 or 0)
		msg:addByte(api.clampByte(api.getDifficultyForLevel(player:getLevel())))
		msg:addU32(api.clampU32(state.meta.nextWeeklyReset))
		msg:addByte(state.general.weeklyExpansionUnlocked and 1 or 0)
		msg:addU32(api.clampU32(api.rules.getWeeklyRewardPoints(state)))
		local soulsealsTail = api.usesWeeklySoulsealsTail(player)
		if soulsealsTail then
			msg:addU32(api.clampU32(state.weekly.soulseals))
		end
		api.diagnostics.trace("send", "window player='{}' opcode=0x{} window={} kills={} items={} selectionPending={} soulsealsTail={}", api.diagnostics.playerName(player), api.diagnostics.hexByte(api.packet.serverTaskboard), api.window.weekly, killCount, itemCount, state.weekly.selectionPending, soulsealsTail)
		msg:sendToPlayer(player)
		wire.sendBalances(player, state)
	end

	function wire.sendShop(player, state)
		wire.sendElite(player, state)
		local msg = NetworkMessage()
		sendHeader(msg, api.window.shop)
		local offers = api.config.shopOffers or {}
		local offerCount = api.getShopOfferCount()
		local official1540 = api.supportsTaskboard1540(player)
		msg:addByte(offerCount + 1 + (official1540 and 3 or 0))
		for index = 1, offerCount do
			local offer = offers[index]
			msg:addByte(api.clampByte(offer.kind))
			msg:addString(tostring(offer.name or ""))
			msg:addString(tostring(offer.description or ""))
			if offer.kind == api.offerKind.outfit then
				local outfit = api.getOutfitOfferData(offer)
				msg:addU32(api.clampU32(api.getOutfitLookType(player, offer)))
				msg:addByte(api.clampByte(outfit and outfit.addon or 0))
			else
				msg:addU32(api.clampU32(offer.id))
			end
			if offer.kind == api.offerKind.decoration then
				msg:addU32(api.clampU32(offer.secondId))
			end
			msg:addU32(api.getShopOfferPrice(offer) or 0)
			msg:addByte(api.clampByte(api.rules.getShopOfferState(player, state, offer)))
		end

		local storedWheelMultiplier = api.normalizeWheelMultiplier(state.wheel.multiplier)
		local wheelMultiplier = math.min(storedWheelMultiplier, api.config.wheel.maximumMultiplier)
		local wheelPrice = api.getWheelPrice(wheelMultiplier)
		msg:addByte(api.offerKind.wheelBonus)
		msg:addU16(wheelMultiplier)
		msg:addU32(wheelPrice)
		local wheelState = api.offerState.available
		if storedWheelMultiplier > api.config.wheel.maximumMultiplier then
			wheelState = api.offerState.bought
		elseif (type(player.getTaskHuntingPoints) == "function" and player:getTaskHuntingPoints() or 0) < wheelPrice then
			wheelState = api.offerState.notEnoughPoints
		end
		msg:addByte(wheelState)
		if official1540 then
			-- 15.40 (client.exe 140594a70): 5 Elite Promotion Points (u16), 6 weekly Talisman and 7 Reroll Token limit (no extra
			-- field), each with the price (u32) and the state (u8). The u16 is the number of the point on sale, or of the last
			-- one when all are bought
			local elite = api.rules.getEliteOffers(state)
			local points = state.general.elitePoints or 0
			local function eliteState(offer)
				if offer.soldOut then
					return api.offerState.bought
				end
				return points < offer.price and api.offerState.notEnoughPoints or api.offerState.available
			end
			msg:addByte(5)
			msg:addU16(math.min((state.eliteWheel.multiplier or 1), elite.promotion.limit))
			msg:addU32(elite.promotion.price)
			msg:addByte(eliteState(elite.promotion))
			msg:addByte(6)
			msg:addU32(elite.talisman.price)
			msg:addByte(eliteState(elite.talisman))
			msg:addByte(7)
			msg:addU32(elite.rerollLimit.price)
			msg:addByte(eliteState(elite.rerollLimit))
		end
		api.diagnostics.trace("send", "window player='{}' opcode=0x{} window={} offers={} wheelMultiplier={} wheelState={}", api.diagnostics.playerName(player), api.diagnostics.hexByte(api.packet.serverTaskboard), api.window.shop, offerCount + 1 + (official1540 and 3 or 0), wheelMultiplier, wheelState)
		msg:sendToPlayer(player)
		wire.sendBalances(player, state)
	end

	function wire.sendWindow(player, state, window)
		if window == api.window.weekly then
			return wire.sendWeekly(player, state)
		end
		if window == api.window.shop then
			return wire.sendShop(player, state)
		end
		return wire.sendBounty(player, state)
	end

	function wire.sendSoulpit(player, raceIds)
		local msg = NetworkMessage()
		msg:addByte(api.packet.serverSoulpit)
		local raceCount = recordCount(raceIds, 0xFFFF)
		msg:addU16(raceCount)
		for index = 1, raceCount do
			local raceId = raceIds[index]
			msg:addU16(api.clampU16(raceId))
		end
		msg:sendToPlayer(player)
	end
end
