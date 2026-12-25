local condition = Condition(CONDITION_OUTFIT)
condition:setOutfit({ lookType = 267 })
condition:setTicks(-1)

local conditions = {
	CONDITION_POISON,
	CONDITION_FIRE,
	CONDITION_ENERGY,
	CONDITION_PARALYZE,
	CONDITION_DRUNK,
	CONDITION_DROWN,
	CONDITION_FREEZING,
	CONDITION_DAZZLED,
	CONDITION_CURSED,
	CONDITION_BLEEDING,
	CONDITION_ROOTED,
	CONDITION_FEARED,
}

-- manual 5.3.7: no Invisible (spell) and no stealth ring (ring slot ability) in the water
local invisibleSources = { CONDITIONID_COMBAT, CONDITIONID_RING }

local swimming = MoveEvent()

function swimming.onStepIn(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return false
	end

	for i = 1, #conditions do
		player:removeCondition(conditions[i])
	end

	for i = 1, #invisibleSources do
		player:removeCondition(CONDITION_INVISIBLE, invisibleSources[i])
	end

	-- the swimming outfit replaces Creature Illusion and Chameleon (same outfit condition)
	player:addCondition(condition)
	player:addAchievementProgress("Waverider", 100000)
	return true
end

swimming:type("stepin")
swimming:id(unpack(swimmingTiles))
swimming:register()

swimming = MoveEvent()

function swimming.onStepOut(creature, item, position, fromPosition)
	local player = creature:getPlayer()
	if not player then
		return false
	end

	player:removeCondition(CONDITION_OUTFIT)
	return true
end

swimming:type("stepout")
swimming:id(unpack(swimmingTiles))
swimming:register()
