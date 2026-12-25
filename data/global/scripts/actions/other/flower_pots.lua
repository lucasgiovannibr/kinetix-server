-- Plants in flower pots, all the year. A pot has to be watered with a watering can whenever its earth is dry (after 20 hours, see the
-- decay of the items): planted, sprout, young plant, fully grown. A withered plant goes back to the young stage.
-- Ice flower seeds on a fully grown plant keep it as it is for ever.
FlowerPots = FlowerPots or {}

-- young, young and dry, grown, grown and dry, withered, everlasting
FlowerPots.plants = {
	{ 331, 332, 339, 340, 325, 14033 }, -- lizard tongue
	{ 333, 334, 341, 342, 326, 14034 }, -- dryad's heart
	{ 335, 336, 343, 344, 327, 14036 }, -- midnight bloom
	{ 337, 338, 345, 346, 328, 14035 }, -- ember queen
	{ 9069, 9070, 9077, 9078, 9071, 14038 }, -- finger snapper
	{ 9073, 9074, 9075, 9076, 9072, 14037 }, -- fairy dancer
}
FlowerPots.planted = 316

local SPROUT, SPROUT_DRY = 321, 329
local water = { [324] = SPROUT, [330] = FlowerPots.planted }
local moist = { [FlowerPots.planted] = true, [SPROUT] = true }
local grows, everlasting = {}, {}
for _, plant in ipairs(FlowerPots.plants) do
	local young, youngDry, grown, grownDry, withered, forever = unpack(plant)
	water[youngDry], water[grownDry], water[withered] = grown, grown, young
	moist[young], moist[grown] = true, true
	grows[youngDry] = true
	everlasting[grown], everlasting[grownDry] = forever, forever
end

-- What the pot becomes with water
---@return number|nil id, boolean|nil grown the plant reached the last stage
function FlowerPots.water(id)
	if id == SPROUT_DRY then
		return FlowerPots.plants[math.random(#FlowerPots.plants)][1], false
	end
	return water[id], grows[id] == true
end

function FlowerPots.preserve(id)
	return everlasting[id]
end

local function change(item, id)
	item:transform(id)
	item:decay()
end

local wateringCan = Action()
function wateringCan.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not target or not target:isItem() then
		return false
	end
	if moist[target:getId()] then
		player:sendTextMessage(MESSAGE_FAILURE, "The earth is still moist.")
		return true
	end
	local id, grown = FlowerPots.water(target:getId())
	if not id then
		return false
	end
	change(target, id)
	player:getPosition():sendMagicEffect(CONST_ME_WATERSPLASH)
	if grown then
		player:addAchievementProgress("Green Thumb", 100)
	end
	return true
end
wateringCan:id(650)
wateringCan:register()

local iceSeeds = Action()
function iceSeeds.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	local id = target and target:isItem() and FlowerPots.preserve(target:getId())
	if not id then
		return false
	end
	target:transform(id)
	item:remove(1)
	player:getPosition():sendMagicEffect(CONST_ME_ICEATTACK)
	player:addAchievement("Preservationist")
	return true
end
iceSeeds:id(13844)
iceSeeds:register()
