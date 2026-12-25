-- Bakragore's Taints (Rotten Blood Quest): state, party level and the results of the boss fights.
-- The penalties and the bonuses are in scripts/quests/rotten_blood_quest/taints.lua
RottenBlood = {
	BAG_YOU_COVET = 43895,
	TAINTED_HEART = 43854,
	DARKLIGHT_HEART = 43855,
	MAX_TAINTS = 4,
	RESET_SECONDS = 68 * 60 * 60, -- A Bloodshade takes the taints away 68 hours after the last one
	EXPERIENCE_PER_TAINT = 1.045, -- known for the final taint (4.5%); ASSUMED(15.40): the others give the same
	SECOND_LOOT_PER_TAINT = 7.8, -- %
	BAG_CHANCE_PER_TAINT = 0.1, -- ASSUMED(15.40): the chance grows with the taints, the percentage was never revealed
	ESSENCE_CHANCE = 5, -- %, ASSUMED(15.40): with the final taint
	ESSENCE_CHANCE_PER_TAINT = 2.5, -- %, ASSUMED(15.40): more for each regular taint

	children = { "murcion", "chagorz", "ichgahal", "vemiath" },
	essences = { murcion = 43501, ichgahal = 43502, vemiath = 43503, chagorz = 43504 },

	-- element: what the creatures of the area gain with the third taint
	areas = {
		{ name = "Jaded Roots", from = { x = 33795, y = 31645 }, to = { x = 33945, y = 31775 }, element = COMBAT_DEATHDAMAGE, effect = CONST_ME_MORTAREA, heart = 43854 },
		{ name = "Putrefactory", from = { x = 33990, y = 31655 }, to = { x = 34125, y = 31770 }, element = COMBAT_EARTHDAMAGE, effect = CONST_ME_HITBYPOISON, heart = 43854 },
		{ name = "Gloom Pillars", from = { x = 33795, y = 31808 }, to = { x = 33930, y = 31935 }, element = COMBAT_ENERGYDAMAGE, effect = CONST_ME_ENERGYHIT, heart = 43855 },
		{ name = "Darklight Core", from = { x = 33985, y = 31808 }, to = { x = 34140, y = 31935 }, element = COMBAT_FIREDAMAGE, effect = CONST_ME_HITBYFIRE, heart = 43855 },
		{ boss = "murcion", from = { x = 32999, y = 32359 }, to = { x = 33019, y = 32376 }, element = COMBAT_DEATHDAMAGE, effect = CONST_ME_MORTAREA },
		{ boss = "ichgahal", from = { x = 32998, y = 32326 }, to = { x = 33018, y = 32343 }, element = COMBAT_EARTHDAMAGE, effect = CONST_ME_HITBYPOISON },
		{ boss = "chagorz", from = { x = 33034, y = 32357 }, to = { x = 33052, y = 32376 }, element = COMBAT_ENERGYDAMAGE, effect = CONST_ME_ENERGYHIT },
		{ boss = "vemiath", from = { x = 33035, y = 32327 }, to = { x = 33053, y = 32345 }, element = COMBAT_FIREDAMAGE, effect = CONST_ME_HITBYFIRE },
		{ boss = "bakragore", from = { x = 33034, y = 32389 }, to = { x = 33053, y = 32410 }, element = COMBAT_DEATHDAMAGE, effect = CONST_ME_MORTAREA },
	},

	monsters = {
		["bloated man-maggot"] = true,
		["mycobiontic beetle"] = true,
		["oozing corpus"] = true,
		["sopping corpus"] = true,
		["meandering mushroom"] = true,
		["oozing carcass"] = true,
		["rotten man-maggot"] = true,
		["sopping carcass"] = true,
		["converter"] = true,
		["darklight construct"] = true,
		["darklight emitter"] = true,
		["wandering pillar"] = true,
		["darklight matter"] = true,
		["darklight source"] = true,
		["darklight striker"] = true,
		["walking pillar"] = true,
	},
}

-- fights[boss] = { level, final, active, players = { [creature id] = guid } }
local fights = {}
-- penalties are asked for on every hit: kept for one second
local cache = {}

local function questKV(guid)
	return KV.scoped("player"):scoped(tostring(guid)):scoped("rotten-blood-quest")
end

function RottenBlood.getArea(position)
	if position.z < 13 or position.z > 15 then
		return nil
	end
	for _, area in ipairs(RottenBlood.areas) do
		if position.x >= area.from.x and position.x <= area.to.x and position.y >= area.from.y and position.y <= area.to.y then
			return area
		end
	end
	return nil
end

function RottenBlood.getTaints(guid)
	return questKV(guid):get("taints") or 0
end

function RottenBlood.hasFinalTaint(guid)
	return questKV(guid):get("final-taint") == true
end

function RottenBlood.hasTaintFrom(guid, bossName)
	return questKV(guid):scoped(bossName):get("taint") == true
end

-- Taints won before each boss was remembered: the bosses with a kill on record are taken as their origin
function RottenBlood.convertOldTaints(guid)
	local kv = questKV(guid)
	local taints = kv:get("taints") or 0
	local known = 0
	for _, bossName in ipairs(RottenBlood.children) do
		if RottenBlood.hasTaintFrom(guid, bossName) then
			known = known + 1
		end
	end
	for _, bossName in ipairs(RottenBlood.children) do
		local killed = taints >= RottenBlood.MAX_TAINTS or kv:scoped(bossName):get("cooldown")
		if known < taints and killed and not RottenBlood.hasTaintFrom(guid, bossName) then
			kv:scoped(bossName):set("taint", true)
			known = known + 1
		end
	end
end

local function tell(guid, message)
	cache = {}
	local player = Player(guid)
	if player and player:getGuid() == guid then
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, message)
	end
end

function RottenBlood.addTaint(guid, bossName)
	local kv = questKV(guid)
	local taints = math.min(RottenBlood.getTaints(guid) + 1, RottenBlood.MAX_TAINTS)
	kv:scoped(bossName):set("taint", true)
	kv:set("taints", taints)
	kv:set("last-taint-time", os.time())
	tell(guid, string.format("You have gained a taint of Bakragore. You have %d now.", taints))
end

function RottenBlood.resetTaints(guid, includingFinal)
	local kv = questKV(guid)
	kv:set("taints", 0)
	for _, bossName in ipairs(RottenBlood.children) do
		kv:scoped(bossName):remove("taint")
	end
	if includingFinal then
		kv:remove("final-taint")
	end
	tell(guid, "Your taints of Bakragore have been reset.")
end

function RottenBlood.canReset(guid)
	local last = questKV(guid):get("last-taint-time")
	return not last or os.time() >= last + RottenBlood.RESET_SECONDS
end

-- Lowest number of taints of the players, and if all of them have the final one
local function lowestTaints(guids)
	local level, final
	for _, guid in pairs(guids) do
		local taints = RottenBlood.getTaints(guid)
		level = math.min(level or taints, taints)
		final = final ~= false and RottenBlood.hasFinalTaint(guid)
	end
	return level or 0, final == true
end

-- What a player suffers here: { level = 0 to 4, final = boolean, area }, or nil outside of the Rotten Blood areas.
-- The level is the lowest of the party members who are in these areas; the final taint is of each player, except in a boss
-- room, where the whole team needs it.
function RottenBlood.getPenalties(player)
	local area = RottenBlood.getArea(player:getPosition())
	if not area then
		return nil
	end

	local now = os.time()
	local known = cache[player:getId()]
	if known and known.time == now and known.area == area then
		return known
	end

	local result = { time = now, area = area }
	local fight = area.boss and fights[area.boss]
	if fight then
		result.level, result.final = fight.level, fight.final
	else
		local guids = { player:getGuid() }
		local party = player:getParty()
		if party then
			local members = party:getMembers()
			table.insert(members, party:getLeader())
			for _, member in ipairs(members) do
				if RottenBlood.getArea(member:getPosition()) then
					table.insert(guids, member:getGuid())
				end
			end
		end
		result.level = lowestTaints(guids)
		result.final = RottenBlood.hasFinalTaint(player:getGuid())
	end
	cache[player:getId()] = result
	return result
end

-- 1 to 4: regular taints; 5: only the final one; 6 to 9: final and regular
function RottenBlood.getIcon(penalties)
	if not penalties then
		return 0
	end
	return penalties.final and 5 + penalties.level or penalties.level
end

-- Regular taints and the final one, for the bonuses
function RottenBlood.countForBonus(penalties)
	return penalties and penalties.level + (penalties.final and 1 or 0) or 0
end

function RottenBlood.getExperienceFactor(player, monsterName)
	if not RottenBlood.monsters[monsterName:lower()] then
		return 1
	end
	return RottenBlood.EXPERIENCE_PER_TAINT ^ RottenBlood.countForBonus(RottenBlood.getPenalties(player))
end

function RottenBlood.startFight(bossName, bossPosition, players)
	local guids = {}
	for _, player in ipairs(players) do
		guids[player:getId()] = player:getGuid()
	end
	local level, final = lowestTaints(guids)
	fights[bossName] = { level = level, final = final, active = true, players = guids }
	cache = {}

	-- Second taint: one more Elder Bloodjaw, three with the final taint
	if level >= 2 then
		for _ = 1, final and 3 or 1 do
			Game.createMonster("Elder Bloodjaw", bossPosition, true, true)
		end
	end
end

-- A taint for whoever hurt the boss, does not have the one of this boss and has the lowest number of the team
function RottenBlood.winChildFight(bossName, damageMap)
	local fight = fights[bossName]
	if not fight or not fight.active then
		return
	end
	fight.active = false
	for playerId, guid in pairs(fight.players) do
		if damageMap[playerId] and RottenBlood.getTaints(guid) == fight.level and fight.level < RottenBlood.MAX_TAINTS and not RottenBlood.hasTaintFrom(guid, bossName) then
			RottenBlood.addTaint(guid, bossName)
		end
	end
end

function RottenBlood.winBakragoreFight(damageMap)
	local fight = fights.bakragore
	if not fight or not fight.active then
		return
	end
	fight.active = false
	for playerId, guid in pairs(fight.players) do
		if damageMap[playerId] then
			local kv = questKV(guid)
			kv:set("bakragore", true)
			kv:set("final-taint", true)
			kv:set("last-taint-time", os.time())
			RottenBlood.resetTaints(guid)
			tell(guid, "You have gained the final taint of Bakragore.")
		end
	end
end

-- The whole team loses its last two taints and the progress of two bosses, the same for everybody
function RottenBlood.failBakragoreFight()
	local fight = fights.bakragore
	if not fight or not fight.active then
		return
	end
	fight.active = false
	local names = { unpack(RottenBlood.children) }
	local first = table.remove(names, math.random(#names))
	local second = table.remove(names, math.random(#names))
	for _, guid in pairs(fight.players) do
		local kv = questKV(guid)
		kv:set("taints", math.max(RottenBlood.getTaints(guid) - 2, 0))
		kv:scoped(first):remove("taint")
		kv:scoped(second):remove("taint")
		tell(guid, string.format("You have lost your last two taints. You have to defeat %s and %s again.", first:titleCase(), second:titleCase()))
	end
end

-- Chance (of 100000) of the bag you covet: grows with the taints the team had in the fight
function RottenBlood.getBagChance(monsterName, chance)
	local bossName = monsterName:lower()
	if not RottenBlood.essences[bossName] then
		return chance
	end
	return chance * (1 + RottenBlood.BAG_CHANCE_PER_TAINT * RottenBlood.countForBonus(fights[bossName]))
end

-- Essence of the boss, only with the final taint. Returns the item id or nil.
function RottenBlood.rollEssence(monsterName)
	local bossName = monsterName:lower()
	local fight = fights[bossName]
	if not RottenBlood.essences[bossName] or not fight or not fight.final then
		return nil
	end
	local chance = RottenBlood.ESSENCE_CHANCE + RottenBlood.ESSENCE_CHANCE_PER_TAINT * fight.level
	return math.random(1000) <= chance * 10 and RottenBlood.essences[bossName] or nil
end

function RottenBlood.forgetPlayer(playerId)
	cache[playerId] = nil
end

-- Talk about the taints with A Bloodshade. Returns true when the message was answered.
-- ASSUMED(15.40): the rule is known (68 hours, all or only the regular ones), the sentences are not
function RottenBlood.onSayToBloodshade(npcHandler, npc, player, message)
	local playerId, guid = player:getId(), player:getGuid()
	local topic = npcHandler:getTopic(playerId)
	local taints, final = RottenBlood.getTaints(guid), RottenBlood.hasFinalTaint(guid)

	if MsgContains(message, "taint") and topic ~= 20 then
		if taints == 0 and not final then
			npcHandler:say("You do not bear any taint of Bakragore, mortal.", npc, player)
			npcHandler:setTopic(playerId, 0)
		elseif not RottenBlood.canReset(guid) then
			npcHandler:say("Your last taint is still too fresh. Come back when 68 hours have passed since you received it.", npc, player)
			npcHandler:setTopic(playerId, 0)
		elseif final and taints > 0 then
			npcHandler:say("Do you want to lose {all} taints or only the {regular} ones?", npc, player)
			npcHandler:setTopic(playerId, 20)
		else
			npcHandler:say("Do you want me to take your taints from you?", npc, player)
			npcHandler:setTopic(playerId, 21)
		end
		return true
	end

	if topic ~= 20 and topic ~= 21 then
		return false
	end

	npcHandler:setTopic(playerId, 0)
	if topic == 20 and MsgContains(message, "regular") then
		RottenBlood.resetTaints(guid, false)
	elseif (topic == 20 and MsgContains(message, "all")) or (topic == 21 and MsgContains(message, "yes")) then
		RottenBlood.resetTaints(guid, true)
	else
		npcHandler:say("Then keep them.", npc, player)
		return true
	end
	npcHandler:say("So be it. The taints are gone.", npc, player)
	return true
end
