-- World quests of the year: what they share. Each one counts something for the whole world, and when the count is reached the world
-- has a reward for some days, from the server save after the last day of the event.
--   WorldQuest.new("name", { needed = 500, rewardTime = seconds, experience = 1.5 })
-- "experience" is the factor for everybody while the reward lasts. The marks of a player hold for one edition of the event.
WorldQuest = WorldQuest or { quests = {} }
WorldQuest.__index = WorldQuest

-- an event that was not seen for this long begins a new edition
local EDITION_GAP = 3 * 24 * 60 * 60

function WorldQuest.new(name, config)
	local quest = setmetatable({ name = name, config = config, reward = false }, WorldQuest)
	WorldQuest.quests[name] = quest
	return quest
end

function WorldQuest:store()
	return kv.scoped(self.name)
end

function WorldQuest:number(key)
	return tonumber(self:store():get(key)) or 0
end

function WorldQuest:edition()
	return self:number("edition")
end

function WorldQuest:progress()
	return self:number("progress")
end

---@return boolean this amount completed the quest of the world
function WorldQuest:add(amount)
	local before = self:progress()
	self:store():set("progress", before + amount)
	return before < self.config.needed and before + amount >= self.config.needed
end

function WorldQuest:isDone()
	return self:progress() >= self.config.needed
end

-- Called while the event is on
---@return boolean a new edition began
function WorldQuest:keepEdition(now)
	local store, new = self:store(), now - self:number("last-seen") > EDITION_GAP
	if new then
		store:set("edition", self:edition() + 1)
		store:set("progress", 0)
		store:set("reward-until", 0)
	end
	store:set("last-seen", now)
	return new
end

-- Called at the start of the server without the event: begins once the reward of a finished quest
---@return boolean the world has the reward now
function WorldQuest:updateReward(now)
	if self:isDone() and self:number("reward-until") == 0 and now - self:number("last-seen") < self.config.rewardTime then
		self:store():set("reward-until", now + self.config.rewardTime)
	end
	self.reward = now < self:number("reward-until")
	return self.reward
end

-- true while the last edition is recent enough for the players to claim what they earned
function WorldQuest:canClaim(now)
	return self:edition() > 0 and now - self:number("last-seen") < self.config.rewardTime
end

-- ---------------------------------------------------------------- marks of the players

function WorldQuest:playerStore(player)
	return player:kv():scoped("world-quest"):scoped(self.name)
end

function WorldQuest:getMark(player, key)
	return tonumber(self:playerStore(player):scoped(tostring(self:edition())):get(key)) or 0
end

function WorldQuest:setMark(player, key, value)
	self:playerStore(player):scoped(tostring(self:edition())):set(key, value)
end

-- number that never goes back, for all the years
function WorldQuest:addTotal(player, key, amount)
	local store = self:playerStore(player)
	local total = (tonumber(store:get(key)) or 0) + amount
	store:set(key, total)
	return total
end

function WorldQuest:getTotal(player, key)
	return tonumber(self:playerStore(player):get(key)) or 0
end

-- ---------------------------------------------------------------- helpers of the scripts

function WorldQuest.getExperienceFactor()
	local factor = 1
	for _, quest in pairs(WorldQuest.quests) do
		if quest.reward and quest.config.experience then
			factor = factor * quest.config.experience
		end
	end
	return factor
end

function WorldQuest.broadcast(message)
	Game.broadcastMessage(message, MESSAGE_EVENT_ADVANCE)
end

function WorldQuest.placeNpc(name, position)
	local npc = Game.createNpc(name, position)
	if npc then
		npc:setMasterPos(npc:getPosition())
	else
		logger.warn("[WorldQuest] could not create {} at {}", name, position)
	end
	return npc
end

-- Creates up to "amount" monsters around the position
---@return table ids
function WorldQuest.placeMonsters(name, position, amount, radius)
	local ids = {}
	for _ = 1, amount do
		for _ = 1, 20 do
			local place = Position(position.x + math.random(-radius, radius), position.y + math.random(-radius, radius), position.z)
			local tile = Tile(place)
			if tile and tile:isWalkable(true, nil, true, true) then
				local monster = Game.createMonster(name, place)
				if monster then
					ids[#ids + 1] = monster:getId()
					break
				end
			end
		end
	end
	return ids
end

function WorldQuest.addLoot(monsters, items)
	for _, name in ipairs(monsters) do
		local monsterType = MonsterType(name)
		if monsterType then
			monsterType:createLoot(items)
		else
			logger.warn("[WorldQuest] unknown monster {}", name)
		end
	end
end

-- Scripts that wait for items thrown somewhere: callback(player, item, count, position) returns true when it was for them
local moved = {}
function WorldQuest.onItemMoved(callback)
	moved[#moved + 1] = callback
end

function WorldQuest.itemMoved(player, item, count, position)
	if position.x == CONTAINER_POSITION then
		return false
	end
	for _, callback in ipairs(moved) do
		if callback(player, item, count, position) then
			return true
		end
	end
	return false
end
