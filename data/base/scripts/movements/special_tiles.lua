local increasing = { [419] = 420, [431] = 430, [452] = 453, [563] = 564, [549] = 562, [10145] = 10146 }
local decreasing = { [420] = 419, [430] = 431, [453] = 452, [564] = 563, [562] = 549, [10146] = 10145 }

-- the limit DepotChest enforces on the whole depot (Player::getMaxDepotItems)
local function getDepotSlots(player)
	local groupLimit = player:getGroup():getMaxDepotItems()
	if groupLimit ~= 0 then
		return groupLimit
	end
	local premium = player:isPremium() or player:hasGroupFlag(IsAlwaysPremium)
	return configManager.getNumber(premium and configKeys.PREMIUM_DEPOT_LIMIT or configKeys.FREE_DEPOT_LIMIT)
end

-- every item or stack uses one slot, also inside containers; a stack counts all its units
local function getDepotUsage(player)
	local items, slots = 0, 0
	for id = 1, configManager.getNumber(configKeys.DEPOT_BOXES) do
		for _, item in ipairs(player:getDepotChest(id, true):getItems(true)) do
			slots = slots + 1
			items = items + (ItemType(item:getId()):isStackable() and item:getCount() or 1)
		end
	end
	return items, slots
end

local function checkAndSendDepotMessage(player)
	local nearDepot = false
	for _, direction in ipairs(DIRECTIONS_TABLE) do
		local playerPosition = player:getPosition()
		playerPosition:getNextPosition(direction)

		local tile = playerPosition:getTile()
		if tile then
			local depotItem = tile:getItemByType(ITEM_TYPE_DEPOT)
			if depotItem then
				local depotItems, depotSlots = getDepotUsage(player)
				local depotMessage = string.format("Your depot contains %d item%s using %d out of %d available slots.", depotItems, depotItems ~= 1 and "s" or "", depotSlots, getDepotSlots(player))
				local stashCount = player:getStashCount()
				local stashMessage = string.format("Your stash contains %d item%s.", stashCount, stashCount ~= 1 and "s" or "")

				player:sendTextMessage(MESSAGE_STATUS, string.format("%s %s", depotMessage, stashMessage))
				player:setSpecialContainersAvailable(true, true, true)
				nearDepot = true
			end
		end
	end
	if nearDepot then
		player:addAchievementProgress("Safely Stored Away", 1000)
	end
	return true
end

local tile = MoveEvent()

function tile.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return true
	end

	if not increasing[item.itemid] then
		return true
	end

	item:transform(increasing[item.itemid])

	if item.actionid >= 1000 then
		if player:getLevel() < item.actionid - 1000 then
			player:teleportTo(fromPosition, false)
			position:sendMagicEffect(CONST_ME_MAGIC_BLUE)
			player:sendTextMessage(MESSAGE_LOOK, "The tile seems to be protected against unwanted intruders.")
		end
		return true
	end

	if Tile(position):hasFlag(TILESTATE_PROTECTIONZONE) then
		return checkAndSendDepotMessage(player)
	end

	if item.actionid ~= 0 and player:getStorageValue(item.actionid) <= 0 then
		player:teleportTo(fromPosition, false)
		position:sendMagicEffect(CONST_ME_MAGIC_BLUE)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "The tile seems to be protected against unwanted intruders.")
		return true
	end
	return true
end

for index, value in pairs(increasing) do
	tile:id(index)
end

tile:type("stepin")
tile:register()

tile = MoveEvent()

function tile.onStepOut(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return true
	end

	if not decreasing[item.itemid] then
		return true
	end

	item:transform(decreasing[item.itemid])
	player:setSpecialContainersAvailable(false, false, false)
	return true
end

for index, value in pairs(decreasing) do
	tile:id(index)
end

tile:type("stepout")
tile:register()
