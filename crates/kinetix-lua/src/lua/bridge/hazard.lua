-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- The hazard of Gnomprona. The engine knows the level that counts for each
-- player and what it does in a fight; here is what players unlock, the primal
-- pods and the Plunder Patriarch.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old = classes.old

local hazard = {}

local GARDENS = "hazard.gnomprona-gardens"
local BOSS = "the primal menace"
-- ASSUMED(15.40): the chances of both, for each level, come from Canary.
local POD_CHANCE, PATRIARCH_CHANCE = 87, 25 -- in 10,000 and in 100,000
-- In milliseconds: from when a pod hurts who steps on it, and when it opens.
local POD_HURTS, POD_OPENS = 2000, 4000

-------------------------------------------------------------- for the scripts

function Player:getHazardSystemPoints()
	return native.hazard(self) or 0
end

-- The level it wants. What counts depends on the party and on the place.
function Player:setHazardSystemPoints(level)
	native.set_hazard(self, math.min(math.max(math.floor(tonumber(level) or 0), 0), 65535))
	return true
end

function Monster:hazard(dangerous)
	if dangerous ~= nil then
		native.spare_hazard(self, not dangerous)
	end
	return native.is_hazardous(self) or false
end

-- A monster has all of the hazard or nothing of it.
for _, name in ipairs({ "hazardCrit", "hazardDodge", "hazardDamageBoost", "hazardDefenseBoost" }) do
	Monster[name] = function(self, wanted)
		local has = self:hazard()
		if wanted ~= nil and wanted ~= has then
			error("Monster." .. name .. " cannot differ from Monster.hazard in Kinetix", 2)
		end
		return has
	end
end

---------------------------------------------------------------------- prizes

-- Mount and bag are for who defeats the boss at the fifth and at the eleventh
-- level, which unlocks the next one. Gnomadness hands them over.
local function reward(player, level)
	local kept = player:kv():scoped("primal-ordeal")
	if level >= 6 and not kept:get("received-prize") then
		kept:set("received-prize", true)
		player:addMount(202)
		player:addAchievement("Ripp-Ripp Hooray!")
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Congratulations! You received the Noxious Ripptor mount.")
	end
	if level >= 12 and not kept:get("received-bag") and player:addItem(PRIMAL_BAG, 1) then
		kept:set("received-bag", true)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Congratulations! You received a primal bag.")
	end
end

------------------------------------------------------------------------ pods

local function open_pod(position, since)
	local tile = Tile(position)
	local pod = tile and tile:getItemById(ITEM_PRIMAL_POD)
	-- Another one may have grown in the place of this.
	if not pod or pod:getCustomAttribute("since") ~= since then
		return
	end
	pod:remove()
	local beast = Game.createMonster("Fungosaurus", position, false, true)
	if beast then
		-- ASSUMED(15.40): the words of Canary, corrected.
		beast:say("The primal pod explodes and a fungosaurus emerges from it.")
	end
end

local function grow_pod(position)
	local pod = Game.createItem(ITEM_PRIMAL_POD, 1, position)
	if pod then
		local since = native.now()
		pod:setCustomAttribute("since", since)
		kinetix.after(POD_OPENS, open_pod, Position(position), since)
	end
end

local function step_on_pod()
	local event = MoveEvent()
	function event.onStepIn(creature, pod, position)
		local player = creature:getPlayer()
		if not player then
			return true
		end
		local since = pod:getCustomAttribute("since")
		pod:remove()
		if since and native.now() - since >= POD_HURTS then
			player:sendCancelMessage("You stepped too late on the primal pod and it explodes.")
			-- ASSUMED(15.40): one hundredth more for each level, as in Canary.
			local part = player:getHealth() * 5 / 100 * (100 + player:getHazardSystemPoints()) / 100
			local damage = math.ceil(part) + 500
			doTargetCombatHealth(0, player, COMBAT_ICEDAMAGE, -damage, -damage, CONST_ME_ICEAREA)
		end
		return true
	end
	event:id(ITEM_PRIMAL_POD)
	event:register()
end

-- What may come from a monster that was a danger to someone.
local function follow(who, level)
	local monster = old(who)
	if monster:getName():lower() == BOSS then
		local area = Hazard.getByName(GARDENS)
		for _, player in ipairs(classes.all(native.fighters(who))) do
			if area:getPlayerMaxLevel(player) == level then
				area:setPlayerMaxLevel(player, level + 1)
			end
		end
	elseif not monster:getType():isRewardBoss() then
		local position = monster:getPosition()
		if math.random(10000) <= level * POD_CHANCE then
			grow_pod(position)
		elseif math.random(100000) <= level * PATRIARCH_CHANCE then
			local patriarch = Game.createMonster("Plunder Patriarch", position, false, true)
			if patriarch then
				patriarch:hazard(false)
				patriarch:say("The Plunder Patriarch rises from the ashes.")
			end
		end
	end
end

function hazard.fell(who)
	local level = native.hazard_faced(who)
	if level then
		local ok, reason = pcall(follow, who, level)
		if not ok then
			native.log("error", "could not do what follows a hazard: " .. tostring(reason))
		end
	end
end

------------------------------------------------------------------- the areas

-- Tells the engine what a player chose.
function hazard.arrive(player)
	local area = rawget(_G, "Hazard") and Hazard.getByName(GARDENS)
	if area then
		player:setHazardSystemPoints(area:getPlayerCurrentLevel(player))
	end
end

function hazard.after_library()
	local Hazard = rawget(_G, "Hazard")
	if not Hazard or not Hazard.new then
		return
	end
	local function own(class, name, run)
		class[name] = run
		classes.own(run)
	end
	-- Nothing follows the parties: the engine looks at them when it matters.
	own(Player, "updateHazard", function(player)
		hazard.arrive(player)
		return true
	end)
	own(Party, "refreshHazard", function() end)
	own(Hazard, "register", function(area)
		Hazard.areas[area.name] = area
		if configManager.getBoolean(configKeys.TOGGLE_HAZARDSYSTEM) then
			native.region_rule(area.zone.number, "is_hazardous", true)
		end
	end)
	-- Who has the lowest level that counts, and that level.
	own(Hazard, "getHazardPlayerAndPoints", function(area, wounds)
		local lowest, level
		for number in pairs(wounds) do
			local player = Player(number)
			local its = player and player:getHazardSystemPoints() or 0
			if its > 0 and (not level or its < level) then
				lowest, level = player, its
			end
		end
		return lowest, level or area.minLevel
	end)
	local choose = Hazard.setPlayerCurrentLevel
	own(Hazard, "setPlayerCurrentLevel", function(area, player, level)
		local done = choose(area, player, level)
		if done then
			hazard.arrive(player)
			reward(player, level)
		end
		return done
	end)

	-- Levels have no end: there is one at which monsters avoid every attack.
	local gardens = Hazard.new({
		name = GARDENS,
		from = Position(33502, 32740, 13),
		to = Position(33796, 32996, 15),
		maxLevel = math.huge,
	})
	-- The fight of the Magma Bubble is the same for everyone.
	gardens.zone:subtractArea(Position(33633, 32915, 15), Position(33649, 32928, 15))
	gardens.zone:subtractArea(Position(33630, 32887, 15), Position(33672, 32921, 15))
	gardens:register()
	step_on_pod()
	classes.replace("createPrimalPod", grow_pod)

	-- In the official game this boss has to be waited for as the others.
	local maker = getmetatable(BossLever)
	local make = maker.__call
	maker.__call = function(self, config)
		if config.boss and config.boss.name:lower() == BOSS then
			config.disableCooldown = nil
		end
		return make(self, config)
	end
end

return hazard
