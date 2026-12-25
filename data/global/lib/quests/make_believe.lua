-- Make Believe Quest: what the fights of Mimar Haffar, Maior Domus and Phosphorus share.
MakeBelieve = {}

function MakeBelieve.at(center, x, y)
	return Position(center.x + x, center.y + y, center.z)
end

-- Random time in milliseconds between two times in seconds.
function MakeBelieve.between(range)
	return math.random(range[1], range[2]) * 1000
end

function MakeBelieve.distance(a, b)
	return math.max(math.abs(a.x - b.x), math.abs(a.y - b.y)) + (a.z == b.z and 0 or 1000)
end

function MakeBelieve.count(list)
	local total = 0
	for _ in pairs(list) do
		total = total + 1
	end
	return total
end

function MakeBelieve.isFree(position)
	local tile = Tile(position)
	return tile ~= nil and tile:isWalkable(false, true, true, true, true)
end

function MakeBelieve.randomPosition(center, halfWidth, halfHeight, accept)
	for _ = 1, 60 do
		local position = MakeBelieve.at(center, math.random(-halfWidth, halfWidth), math.random(-halfHeight, halfHeight))
		if MakeBelieve.isFree(position) and (not accept or accept(position)) then
			return position
		end
	end
	return nil
end

-- state.minions[id] = true: everything to remove at the end of the fight.
function MakeBelieve.spawn(state, name, position)
	local monster = Game.createMonster(name, position, false, true)
	if monster then
		state.minions[monster:getId()] = true
		position:sendMagicEffect(CONST_ME_TELEPORT)
	end
	return monster
end

function MakeBelieve.removeMonster(id)
	local monster = id and Monster(id)
	if monster then
		monster:remove()
	end
end

-- Living players of the fight, without the staff.
function MakeBelieve.players(state)
	local list = {}
	for _, player in ipairs(Zone(state.zoneName):getPlayers()) do
		if player:getHealth() > 0 and not player:getGroup():getAccess() then
			list[#list + 1] = player
		end
	end
	return list
end

-- Is the position inside a round area?
function MakeBelieve.reaches(center, radius, position)
	return MakeBelieve.distance(position, center) <= radius and math.abs(position.x - center.x) + math.abs(position.y - center.y) <= radius + 1
end

function MakeBelieve.areaEffect(center, radius, effect)
	for x = -radius, radius do
		for y = -radius, radius do
			local position = MakeBelieve.at(center, x, y)
			local tile = MakeBelieve.reaches(center, radius, position) and Tile(position)
			if tile and tile:getGround() and not tile:hasProperty(CONST_PROP_BLOCKSOLID) then
				position:sendMagicEffect(effect)
			end
		end
	end
end

-- Agony damage: a share of the maximum health.
function MakeBelieve.agony(player, share)
	local damage = -math.floor(player:getMaxHealth() * share)
	doTargetCombatHealth(0, player, COMBAT_AGONYDAMAGE, damage, damage, CONST_ME_AGONY)
end

function MakeBelieve.explode(state, center, radius, share)
	MakeBelieve.areaEffect(center, radius, CONST_ME_AGONY)
	for _, player in ipairs(MakeBelieve.players(state)) do
		if MakeBelieve.reaches(center, radius, player:getPosition()) then
			MakeBelieve.agony(player, share)
		end
	end
end

-- The creature stays locked, so that its own mind does not move it: only these steps do.
function MakeBelieve.step(monster, move)
	monster:setMoveLocked(false)
	local moved = move()
	monster:setMoveLocked(true)
	return moved
end

function MakeBelieve.stepTo(monster, position, maxDistance)
	return MakeBelieve.step(monster, function()
		local path = monster:getPathTo(position, 0, maxDistance, true, false, 80)
		if path and path[1] then
			local target = monster:getPosition()
			target:getNextPosition(path[1])
			local tile = Tile(target)
			return tile ~= nil and monster:move(tile) == RETURNVALUE_NOERROR
		end
		return false
	end)
end

function MakeBelieve.wander(monster)
	MakeBelieve.step(monster, function()
		local target = monster:getPosition()
		target:getNextPosition(math.random(DIRECTION_NORTH, DIRECTION_WEST))
		return MakeBelieve.isFree(target) and monster:move(Tile(target)) == RETURNVALUE_NOERROR
	end)
end

-- Text on a tile, for every player of the fight.
function MakeBelieve.shout(state, text, position)
	for _, player in ipairs(Zone(state.zoneName):getPlayers()) do
		player:say(text, TALKTYPE_MONSTER_SAY, false, player, position)
	end
end
