-- Darkfield of the creatures of the Darklight Core: Agony, 2% of the maximum hit points per second for 11 seconds.
-- ASSUMED(15.40): the item of the field is not known, so it is drawn with an effect; how long it stays is not known either.
local FIELD_SECONDS = 5
local AGONY_TURNS = 11
local AGONY_PERCENT = 2

local CROSS = { { 0, 0 }, { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } }

local function burnField(position, secondsLeft)
	local tile = Tile(position)
	if not tile or tile:hasFlag(TILESTATE_PROTECTIONZONE) then
		return
	end

	position:sendMagicEffect(CONST_ME_AGONY)
	for _, creature in ipairs(tile:getCreatures() or {}) do
		local player = creature:getPlayer()
		if player and not player:hasCondition(CONDITION_AGONY) and not player:isInGhostMode() then
			local agony = Condition(CONDITION_AGONY)
			agony:setParameter(CONDITION_PARAM_DELAYED, true)
			agony:addDamage(AGONY_TURNS, 1000, -math.max(1, math.floor(player:getMaxHealth() * AGONY_PERCENT / 100)))
			player:addCondition(agony)
		end
	end

	if secondsLeft > 1 then
		addEvent(burnField, 1000, position, secondsLeft - 1)
	end
end

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	local target = creature:getTarget()
	if not target then
		return false
	end

	-- one tile or a cross
	local center = target:getPosition()
	for i = 1, math.random(2) == 1 and 1 or #CROSS do
		local position = Position(center.x + CROSS[i][1], center.y + CROSS[i][2], center.z)
		local tile = Tile(position)
		if tile and tile:getGround() and not tile:hasProperty(CONST_PROP_BLOCKPROJECTILE) then
			burnField(position, FIELD_SECONDS)
		end
	end
	return true
end

spell:name("darkfield")
spell:words("###954")
spell:blockWalls(true)
spell:needTarget(true)
spell:needLearn(true)
spell:isAggressive(true)
spell:register()
