-- Aiming of the spells that take a position (OTClient only): the client sends "x,y,z,words" right before the words of
-- the spell, and the spell uses that position on its next cast (see death_echo.lua). Modes: crosshair, cursor position
-- and the feet of the target; the client decides which one and only sends the final position.
local OPCODE_SPELL_AIM = 228
local MAX_AGE = 1500 -- ms between the position and the cast
local MAX_DISTANCE = 7

_G.SpellAim = _G.SpellAim or { positions = {} }

-- Same limits for the position that comes with the TALK of the 15.40 client.
local function validAimedPosition(origin, position)
	return position and position.z == origin.z and origin:getDistance(position) <= MAX_DISTANCE and Tile(position) ~= nil
end

-- Returns the position aimed for the spell of that words, or the position of the caster when there is none.
-- 15.40: the aim comes with the TALK (player:getSpellAim): 1 crosshair and 2 cursor carry a position, 3 aims at
-- the target (the caster without one) and 4 at the caster. Older clients still send it by the extended opcode below.
function SpellAim.consume(player, words)
	if player.getSpellAim then
		local option, position = player:getSpellAim()
		local origin = player:getPosition()
		if (option == 1 or option == 2) and validAimedPosition(origin, position) then
			SpellAim.positions[player:getId()] = nil
			return position
		elseif option == 3 then
			local target = player:getTarget()
			SpellAim.positions[player:getId()] = nil
			return target and target:getPosition() or origin
		elseif option == 4 then
			-- "Cast on yourself"
			SpellAim.positions[player:getId()] = nil
			return origin
		end
	end

	local aim = SpellAim.positions[player:getId()]
	SpellAim.positions[player:getId()] = nil
	if aim and aim.words == words and systemTime() - aim.time <= MAX_AGE then
		return aim.position
	end
	return player:getPosition()
end

-- Position of an area spell that is cast with the Target Options of the 15.40 client (crossHairTarget in the official
-- spells.json): returns the position, or nil and a return value when the aim cannot be used.
-- Options of the TALK (ESpellCastOptionalTargetType of the official client): 1 crosshair and 2 cursor carry the position,
-- 3 is the target (the caster without one), 4 is the caster. With no option (0: chat, older clients without an aim by
-- opcode) the spell behaves as 3.
-- The aimed position is refused beyond the range of the spell or behind a wall, and without a target the spell is cast
-- around the caster (observed by the user in the official game, 2026-12-05; the official data files have no range).
function SpellAim.areaPosition(player, words, range)
	local origin = player:getPosition()
	local option, position = 0, nil
	if player.getSpellAim then
		option, position = player:getSpellAim()
	end

	local stored = SpellAim.positions[player:getId()]
	SpellAim.positions[player:getId()] = nil
	if option == 0 and stored and stored.words == words and systemTime() - stored.time <= MAX_AGE then
		-- clients before 15.40: the position came by extended opcode
		option, position = 1, stored.position
	end

	local function reachable(destination)
		return destination.z == origin.z and origin:getDistance(destination) <= range and Tile(destination) ~= nil and origin:isSightClear(destination)
	end

	if option == 1 or option == 2 then
		if not position or not reachable(position) then
			return nil, RETURNVALUE_DESTINATIONOUTOFREACH
		end
		return position
	elseif option == 4 then
		return origin
	end

	local target = player:getTarget()
	if not target then
		return origin
	end
	local targetPosition = target:getPosition()
	if not reachable(targetPosition) then
		return nil, RETURNVALUE_DESTINATIONOUTOFREACH
	end
	return targetPosition
end

local spellAim = CreatureEvent("SpellAim")

function spellAim.onExtendedOpcode(player, opcode, buffer)
	if opcode ~= OPCODE_SPELL_AIM then
		return true
	end

	local x, y, z, words = buffer:match("^(%d+),(%d+),(%d+),([%a ]+)$")
	if not x then
		return true
	end

	local position = Position(tonumber(x), tonumber(y), tonumber(z))
	local origin = player:getPosition()
	if position.z ~= origin.z or origin:getDistance(position) > MAX_DISTANCE or not Tile(position) then
		position = origin
	end
	SpellAim.positions[player:getId()] = { position = position, words = words:lower(), time = systemTime() }
	return true
end

spellAim:register()
