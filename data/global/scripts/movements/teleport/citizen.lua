local config = {
	[9059] = TOWNS_LIST.AB_DENDRIEL,
	[9056] = TOWNS_LIST.CARLIN,
	[9060] = TOWNS_LIST.KAZORDOON,
	[9057] = TOWNS_LIST.THAIS,
	[9058] = TOWNS_LIST.VENORE,
	[9061] = TOWNS_LIST.DARASHIA,
	[9062] = TOWNS_LIST.ANKRAHMUN,
	[9063] = TOWNS_LIST.EDRON,
	[9068] = TOWNS_LIST.FARMINE,
	[9064] = TOWNS_LIST.LIBERTY_BAY,
	[9065] = TOWNS_LIST.PORT_HOPE,
	[9066] = TOWNS_LIST.SVARGROND,
	[9067] = TOWNS_LIST.YALAHAR,
	[9240] = TOWNS_LIST.GRAY_BEACH,
	[9510] = TOWNS_LIST.RATHLETON,
	[9500] = TOWNS_LIST.ROSHAMUUL,
	[9515] = TOWNS_LIST.ISSAVI,
}

-- "Nomad Soul": citizen of all these towns
local nomadTowns = {
	[TOWNS_LIST.AB_DENDRIEL] = true,
	[TOWNS_LIST.ANKRAHMUN] = true,
	[TOWNS_LIST.CARLIN] = true,
	[TOWNS_LIST.DARASHIA] = true,
	[TOWNS_LIST.EDRON] = true,
	[TOWNS_LIST.FARMINE] = true,
	[TOWNS_LIST.KAZORDOON] = true,
	[TOWNS_LIST.LIBERTY_BAY] = true,
	[TOWNS_LIST.PORT_HOPE] = true,
	[TOWNS_LIST.SVARGROND] = true,
	[TOWNS_LIST.THAIS] = true,
	[TOWNS_LIST.VENORE] = true,
	[TOWNS_LIST.YALAHAR] = true,
}

local citizen = MoveEvent()

function citizen.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return true
	end

	local townId = config[item.uid]
	if not townId then
		return true
	end

	local town = Town(townId)
	if not town then
		return true
	end

	if town:getId() == TOWNS_LIST.SVARGROND and player:getStorageValue(Storage.Quest.U8_0.BarbarianTest.Questline) < 8 then
		player:sendTextMessage(MESSAGE_GAME_HIGHLIGHT, "You first need to absolve the Barbarian Test Quest to become citizen!")
		player:teleportTo(town:getTemplePosition())
		player:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
		return true
	end

	player:setTown(town)
	if nomadTowns[townId] then
		AchievementRules.collect(player, 201, "town-" .. townId, 13)
	end
	player:teleportTo(town:getTemplePosition())
	player:getPosition():sendMagicEffect(CONST_ME_TELEPORT)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "You are now a citizen of " .. town:getName() .. ".")
	return true
end

citizen:type("stepin")

for index, value in pairs(config) do
	citizen:uid(index)
end

citizen:register()
