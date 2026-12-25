-- return a dictionary of itemId => { count, gut }
---@param config { factor: number, gut: boolean, filter?: fun(itemType: ItemType, unique: boolean): boolean, itemFactors?: table<number, number> }
---@return LootItems
function MonsterType:generateLootRoll(config, resultTable, player)
	if configManager.getNumber(configKeys.RATE_LOOT) <= 0 then
		return resultTable or {}
	end

	local monsterLoot = self:getLoot() or {}
	local uniqueItems = {}

	local factor = config.factor or 1.0
	if self:isRewardBoss() then
		factor = factor * SCHEDULE_BOSS_LOOT_RATE / 100
	end

	local result = resultTable or {}
	for _, item in ipairs(monsterLoot) do
		local iType = ItemType(item.itemId)

		if config.filter and not config.filter(iType, item.unique) then
			goto continue
		end

		if uniqueItems[item.itemId] then
			goto continue
		end

		if not result[item.itemId] then
			result[item.itemId] = { count = 0, gut = false }
		end

		local chance = item.chance
		local isBagYouDesire = SoulWarQuest and item.itemId == SoulWarQuest.bagYouDesireItemId
		if isBagYouDesire then
			chance = self:calculateBagYouDesireChance(player, chance)
			logger.debug("Final chance for bag you desire: {}, original chance: {}", chance, item.chance)
		end

		if RottenBlood and item.itemId == RottenBlood.BAG_YOU_COVET then
			chance = RottenBlood.getBagChance(self:getName(), chance)
		end

		local dynamicFactor = factor * (math.random(95, 105) / 100)
		local adjustedChance = chance * dynamicFactor
		-- Boss Difficulty System: fator por item (pity das pecas Moonsilver)
		if config.itemFactors and config.itemFactors[item.itemId] then
			adjustedChance = adjustedChance * config.itemFactors[item.itemId]
		end

		local originalChance = chance
		if config.gut and iType:getType() == ITEM_TYPE_CREATUREPRODUCT then
			local charmChance = player:getCharmChance(CHARM_GUT)
			adjustedChance = adjustedChance + math.ceil((adjustedChance * charmChance / 100))
		end

		local randValue = getLootRandom()
		if isBagYouDesire then
			self:updateBagYouDesireKills(player, randValue < adjustedChance)
		end
		if randValue >= adjustedChance then
			goto continue
		end

		local count = 0
		local charges = iType:getCharges()
		if charges > 0 then
			count = charges
		elseif iType:isStackable() then
			local maxc, minc = item.maxCount or 1, item.minCount or 1
			count = math.max(0, randValue % (maxc - minc + 1)) + minc
		else
			count = 1
		end

		local gutTriggered = randValue < chance and randValue > originalChance

		result[item.itemId].count = result[item.itemId].count + count
		result[item.itemId].gut = config.gut and iType:getType() == ITEM_TYPE_CREATUREPRODUCT and gutTriggered
		result[item.itemId].unique = item.unique
		result[item.itemId].subType = item.subType
		result[item.itemId].text = item.text
		result[item.itemId].actionId = item.actionId

		if count > 0 and item.unique then
			uniqueItems[item.itemId] = true
		end

		::continue::
	end

	local essenceId = RottenBlood and player and RottenBlood.rollEssence(self:getName())
	if essenceId and (not config.filter or config.filter(ItemType(essenceId), false)) then
		result[essenceId] = { count = 1, gut = false }
	end

	for itemId, item in pairs(result) do
		if item.count <= 0 then
			result[itemId] = nil
		end
	end

	return result
end
