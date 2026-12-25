-- How to look like a percht and pass the portal to the lair of the Percht Queen.
-- Snow heap and barrel -> stunned bunny -> frozen carrot -> animated snowman -> twig arms, with a broken bell and percht horns.
local config = {
	items = {
		snowHeap = 611,
		snowball = 2992,
		largeSnowball = 30219,
		barrel = 30304,
		softHammer = 30194,
		stunnedBunny = 30302,
		frozenCarrot = 30193,
		brokenBell = 30185,
		perchtHorns = 30186,
		twigArms = 30337,
	},
	perchtLookType = 1161,
	disguiseTime = 10 * 60, -- ASSUMED(15.40): in seconds
	stunTime = 60, -- ASSUMED(15.40): in seconds
	snowmanCooldown = 30 * 60, -- in seconds
	portal = Position(33807, 31090, 9),
	lair = Position(33790, 31105, 9),
	portalReturn = Position(33808, 31090, 9),
}
local items = config.items

local function kv(player)
	return player:kv():scoped("percht-queens-island")
end

local snowHeap = Action()

function snowHeap.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not WinterlightSolsticeActive then
		return false
	end
	player:addItem(items.snowball, 1)
	return true
end

snowHeap:id(items.snowHeap)
snowHeap:register()

local barrel = Action()

function barrel.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if player:getItemCount(items.softHammer) > 0 then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You already have a soft hammer.")
		return true
	end
	if player:addItem(items.softHammer, 1) then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have found a soft hammer.")
	end
	return true
end

barrel:id(items.barrel)
barrel:register()

local softHammer = Action()

function softHammer.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not target or not target.isCreature or not target:isCreature() or not target:isMonster() or target:getName() ~= "Bonny Bunny" then
		return false
	end

	local position = target:getPosition()
	target:remove()
	position:sendMagicEffect(CONST_ME_STUN)
	Game.createItem(items.stunnedBunny, 1, position)
	addEvent(function()
		local tile = Tile(position)
		local bunny = tile and tile:getItemById(items.stunnedBunny)
		if bunny then
			bunny:remove()
		end
	end, config.stunTime * 1000)
	return true
end

softHammer:id(items.softHammer)
softHammer:register()

local stunnedBunny = Action()

function stunnedBunny.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if player:addItem(items.frozenCarrot, 1) then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have found a frozen carrot.")
		item:remove()
	end
	return true
end

stunnedBunny:id(items.stunnedBunny)
stunnedBunny:register()

local snowball = Action()

function snowball.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not WinterlightSolsticeActive or not target or not target.isItem or not target:isItem() or target:getId() ~= items.snowball then
		return false
	end

	-- A stack used on itself needs two snowballs
	if item == target then
		if item:getCount() < 2 then
			return false
		end
		item:remove(2)
	else
		item:remove(1)
		target:remove(1)
	end

	-- The large one cannot be carried: it stays on the ground
	local position = toPosition.x == CONTAINER_POSITION and player:getPosition() or toPosition
	Game.createItem(items.largeSnowball, 1, position)
	position:sendMagicEffect(CONST_ME_ICEAREA)
	return true
end

snowball:id(items.snowball)
snowball:register()

local frozenCarrot = Action()

function frozenCarrot.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not WinterlightSolsticeActive or not target or not target.isItem or not target:isItem() or target:getId() ~= items.largeSnowball then
		return false
	end

	local wait = (kv(player):get("next-snowman") or 0) - os.time()
	if wait > 0 then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You have to wait " .. Game.getTimeInWords(wait) .. " to build another snowman.")
		return true
	end

	local position = target:getPosition()
	if not Game.createMonster("Animated Snowman", position, false, true) then
		return false
	end
	kv(player):set("next-snowman", os.time() + config.snowmanCooldown)
	target:remove()
	item:remove(1)
	position:sendMagicEffect(CONST_ME_ICEAREA)
	return true
end

frozenCarrot:id(items.frozenCarrot)
frozenCarrot:register()

local disguiseItems = { items.brokenBell, items.perchtHorns, items.twigArms }
local disguise = Action()

function disguise.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not target or not target.isItem or not target:isItem() or target:getId() == item:getId() or not table.contains(disguiseItems, target:getId()) then
		return false
	end

	for _, itemId in ipairs(disguiseItems) do
		if player:getItemCount(itemId) < 1 then
			player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You need twig arms, a broken bell and percht horns to look like a percht.")
			return true
		end
	end
	for _, itemId in ipairs(disguiseItems) do
		player:removeItem(itemId, 1)
	end

	local condition = Condition(CONDITION_OUTFIT)
	condition:setOutfit({ lookType = config.perchtLookType })
	condition:setTicks(config.disguiseTime * 1000)
	player:removeCondition(CONDITION_OUTFIT)
	player:addCondition(condition)
	player:getPosition():sendMagicEffect(CONST_ME_MAGIC_BLUE)
	return true
end

disguise:id(items.brokenBell, items.perchtHorns, items.twigArms)
disguise:register()

-- The portal of the map has no destination, so it only obeys this script
local portal = MoveEvent()

function portal.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return true
	end

	if not player:getGroup():getAccess() and player:getOutfit().lookType ~= config.perchtLookType then
		player:teleportTo(config.portalReturn)
		config.portalReturn:sendMagicEffect(CONST_ME_TELEPORT)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Only perchts may enter the lair of their queen.")
		return true
	end

	position:sendMagicEffect(CONST_ME_TELEPORT)
	player:teleportTo(config.lair)
	config.lair:sendMagicEffect(CONST_ME_TELEPORT)
	return true
end

portal:position(config.portal)
portal:register()
