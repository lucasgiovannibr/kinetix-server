return function(api)
	local rules = {}
	-- Kill progress completes before loot is generated, so the final kill needs
	-- a short-lived bonus snapshot bound to the exact player and monster ids.
	local pendingFinalLootBonuses = {}
	api.rules = rules

	local function randomBetween(minimum, maximum)
		minimum = math.floor(api.toFiniteNumber(minimum, 0))
		maximum = math.max(minimum, math.floor(api.toFiniteNumber(maximum, minimum)))
		return math.random(minimum, maximum)
	end

	local function percentage(value, maximum)
		return math.min(maximum or 100, api.clampByte(api.toFiniteNumber(value, 0)))
	end

	local function difficultySettings(difficulty)
		return api.config.bounty.difficulties[api.normalizeDifficulty(difficulty, api.difficulty.beginner)]
	end

	local function playerLevel(player)
		if player and type(player.getLevel) == "function" then
			return math.max(1, math.floor(api.toFiniteNumber(player:getLevel(), 1)))
		end
		return 1
	end

	local function taskMultiplier(kind)
		if kind == api.taskKind.platinum then
			return 8
		end
		if kind == api.taskKind.gold then
			return 4
		end
		if kind == api.taskKind.silver then
			return 2
		end
		return 1
	end

	local function talismanPercent(level)
		-- Level 0 is not "no bonus": the talisman starts at 2.5% before any upgrade
		level = math.max(0, api.toFiniteNumber(level, 0))
		if level <= 15 then
			return 2.5 + (level * 0.5)
		end
		local secondStage = level - 15
		if secondStage <= 40 then
			return 10 + (secondStage * 0.25)
		end
		return 20 + ((secondStage - 40) * 0.1)
	end

	local function talismanDoubleBestiaryChance(level)
		level = math.max(0, api.toFiniteNumber(level, 0))
		if level <= 15 then
			return 5 + level
		end
		local secondStage = level - 15
		if secondStage <= 40 then
			return 20 + (secondStage * 0.5)
		end
		return 40 + ((secondStage - 40) * 0.2)
	end

	local function bestiaryKillAmount(player)
		local amount = 1
		local runtimeConfig = rawget(_G, "configManager")
		local runtimeKeys = rawget(_G, "configKeys")
		if type(runtimeConfig) == "table" and type(runtimeConfig.getNumber) == "function" and type(runtimeKeys) == "table" and runtimeKeys.BESTIARY_KILL_MULTIPLIER ~= nil then
			local ok, configuredAmount = pcall(runtimeConfig.getNumber, runtimeKeys.BESTIARY_KILL_MULTIPLIER)
			if ok then
				amount = math.max(1, math.floor(api.toFiniteNumber(configuredAmount, 1)))
			end
		end

		local runtimeKv = rawget(_G, "KV")
		if type(runtimeKv) == "table" and type(runtimeKv.scoped) == "function" then
			local ok, enabled = pcall(function()
				return runtimeKv.scoped("eventscheduler"):get("double-bestiary")
			end)
			if ok and enabled == true then
				amount = amount * 2
			end
		end

		local runtimeConcoction = rawget(_G, "Concoction")
		if type(runtimeConcoction) == "table" and type(runtimeConcoction.find) == "function" and type(runtimeConcoction.Ids) == "table" then
			local found, concoction = pcall(runtimeConcoction.find, runtimeConcoction.Ids.BestiaryBetterment)
			if found and concoction and type(concoction.active) == "function" then
				local ok, active = pcall(concoction.active, concoction, player)
				if ok and active == true then
					amount = amount * 2
				end
			end
		end
		return math.min(0xFFFFFFFF, amount)
	end

	local function hasEquippedTalisman(player)
		if not player or type(player.getSlotItem) ~= "function" then
			return false
		end
		local ammoSlot = rawget(_G, "CONST_SLOT_AMMO")
		if ammoSlot == nil then
			return false
		end
		local item = player:getSlotItem(ammoSlot)
		return item ~= nil and type(item.getId) == "function" and tonumber(item:getId()) == tonumber(api.config.talisman.itemId)
	end

	local function creatureId(creature)
		if not creature or type(creature.getId) ~= "function" then
			return nil
		end
		local ok, id = pcall(creature.getId, creature)
		id = ok and tonumber(id) or nil
		if not id or id <= 0 then
			return nil
		end
		return math.floor(id)
	end

	local function clearPendingFinalLootBonus(player, monster)
		local monsterId = creatureId(monster)
		local playerId = creatureId(player)
		local pending = monsterId and playerId and pendingFinalLootBonuses[monsterId] or nil
		if not pending then
			return
		end
		pending[playerId] = nil
		if next(pending) == nil then
			pendingFinalLootBonuses[monsterId] = nil
		end
	end

	local function purgeExpiredFinalLootBonuses(now)
		for monsterId, pending in pairs(pendingFinalLootBonuses) do
			for playerId, bonus in pairs(pending) do
				if bonus.expiresAt < now then
					pending[playerId] = nil
				end
			end
			if next(pending) == nil then
				pendingFinalLootBonuses[monsterId] = nil
			end
		end
	end

	local function preserveFinalLootBonus(player, monster, raceId, state)
		local monsterId = creatureId(monster)
		local playerId = creatureId(player)
		local level = state and state.upgrades and state.upgrades.moreLoot or 0
		local bonus = talismanPercent(level) / 100
		if not monsterId or not playerId or bonus <= 0 or not hasEquippedTalisman(player) then
			return
		end

		local now = os.time()
		purgeExpiredFinalLootBonuses(now)
		local pending = pendingFinalLootBonuses[monsterId] or {}
		pending[playerId] = {
			bonus = bonus,
			raceId = tonumber(raceId) or 0,
			expiresAt = now + 5,
		}
		pendingFinalLootBonuses[monsterId] = pending
	end

	local function takeFinalLootBonus(player, monster, raceId)
		local monsterId = creatureId(monster)
		local playerId = creatureId(player)
		local pending = monsterId and playerId and pendingFinalLootBonuses[monsterId] or nil
		local bonus = pending and pending[playerId] or nil
		if not bonus then
			return 0
		end

		pending[playerId] = nil
		if next(pending) == nil then
			pendingFinalLootBonuses[monsterId] = nil
		end
		if bonus.expiresAt < os.time() or bonus.raceId ~= (tonumber(raceId) or 0) then
			return 0
		end
		return bonus.bonus
	end

	local function isWeeklyTalismanTarget(state, raceId)
		if not state or not state.general.weeklyTalismanUpgrade or state.weekly.selectionPending then
			return false
		end
		for _, task in ipairs(state.weekly.kills or {}) do
			if task.raceId == raceId and not task.completed and task.current < task.required then
				return true
			end
		end
		return false
	end

	local function isOpenTask(task, raceId, closedState)
		if task:get("race-id") ~= raceId then
			return false
		end
		local current = tonumber(task:get("current")) or 0
		local required = tonumber(task:get("required")) or 0
		return task:get("state") ~= closedState and current < required
	end

	-- Talisman levels that apply against this creature, or nil. It runs on every hit and
	-- loot roll, so it reads the few keys it needs instead of loading the whole state.
	local function talismanUpgrades(player, raceId)
		if not raceId or raceId == 0 or not api.isEnabled() or not api.isTaskboardEligible(player) or type(player.kv) ~= "function" then
			return nil
		end
		local root = player:kv():scoped(api.config.stateScope)
		local bounty = root:scoped("bounty")
		local task = bounty:scoped("task-0")
		local applies = (tonumber(bounty:get("task-count")) or 0) > 0 and task:get("state") == api.taskState.selected and isOpenTask(task, raceId, api.taskState.completed)

		-- once upgraded, also the open kill tasks of the week ("Any Creature" does not count)
		if not applies and root:scoped("general"):get("weekly-talisman-upgrade") == true then
			local weekly = root:scoped("weekly")
			if weekly:get("selection-pending") == false then
				for index = 0, (tonumber(weekly:get("kill-count")) or 0) - 1 do
					if isOpenTask(weekly:scoped("kill-" .. index), raceId, api.taskState.completed) then
						applies = true
						break
					end
				end
			end
		end
		if not applies then
			return nil
		end

		local upgrades = root:scoped("upgrades")
		local function level(key)
			return math.min(api.config.upgrades.maxLevel, math.max(0, tonumber(upgrades:get(key)) or 0))
		end
		return {
			damage = level("damage"),
			lifeLeech = level("life-leech"),
			moreLoot = level("more-loot"),
			doubleBestiary = level("double-bestiary"),
		}
	end

	-- Chances in percent; `discards` is how often the creature was passed over
	local function taskKindChances(discards)
		local config = api.config.bounty
		local steps = math.max(1, math.floor(api.toFiniteNumber(config.progressiveSteps, 1)))
		local progress = math.min(1, math.max(0, api.toFiniteNumber(discards, 0)) / steps)
		local function grow(base, maximum, round)
			base = percentage(base)
			maximum = math.max(base, percentage(maximum))
			return round(base + ((maximum - base) * progress))
		end
		-- platinum starts at zero and needs at least one discard: rounded up
		local platinum = grow(0, config.platinumTaskMaxChance, math.ceil)
		local gold = percentage(grow(config.goldTaskChance, config.goldTaskMaxChance, math.floor), 100 - platinum)
		local silver = percentage(grow(config.silverTaskChance, config.silverTaskMaxChance, math.floor), 100 - platinum - gold)
		return platinum, gold, silver, progress >= 1
	end
	rules.getTaskKindChances = taskKindChances

	local function kindOfRoll(roll, discards)
		local platinum, gold, silver, guaranteed = taskKindChances(discards)
		if roll <= platinum then
			return api.taskKind.platinum
		end
		if roll <= platinum + gold then
			return api.taskKind.gold
		end
		-- a creature whose chances are full comes at least as silver
		if guaranteed or roll <= platinum + gold + silver then
			return api.taskKind.silver
		end
		return api.taskKind.normal
	end

	-- The second value tells that the same roll without the discards would give a lower kind
	local function randomTaskKind(discards)
		local roll = math.random(1, 100)
		local kind = kindOfRoll(roll, discards)
		return kind, kind > kindOfRoll(roll, 0)
	end

	local function countDiscard(state, raceId)
		local discards = state.bounty.discards or {}
		state.bounty.discards = discards
		discards[raceId] = math.min(api.config.bounty.progressiveSteps, (discards[raceId] or 0) + 1)
	end

	local function bountyPreferences(state)
		local preferred = {}
		local unwanted = {}
		for _, preference in ipairs(state.bounty.preferences or {}) do
			if preference.unlocked then
				local preferredRace = tonumber(preference.preferredRace) or 0
				local unwantedRace = tonumber(preference.unwantedRace) or 0
				if preferredRace > 0 then
					table.insert(preferred, preferredRace)
				end
				if unwantedRace > 0 then
					unwanted[unwantedRace] = true
				end
			end
		end
		return preferred, unwanted
	end

	-- A preferred creature weighs more in the draw; an unwanted one is left out of it
	local function selectBountyEntries(state, difficulty, amount)
		local preferred, unwanted = bountyPreferences(state)
		local preferredWeight = math.max(1, math.floor(api.toFiniteNumber(api.config.bounty.preferredRaceWeight, 1)))
		local weights = {}
		for _, raceId in ipairs(preferred) do
			weights[raceId] = preferredWeight
		end

		amount = math.max(0, math.floor(api.toFiniteNumber(amount, 0)))
		local candidates, rejected = {}, {}
		for _, entry in ipairs(api.catalog.getPool(difficulty)) do
			table.insert(unwanted[entry.raceId] and rejected or candidates, entry)
		end

		local selected = {}
		local function draw(pool)
			local total = 0
			for _, entry in ipairs(pool) do
				total = total + (weights[entry.raceId] or 1)
			end
			local roll = math.random(1, total)
			for index, entry in ipairs(pool) do
				roll = roll - (weights[entry.raceId] or 1)
				if roll <= 0 then
					table.insert(selected, table.remove(pool, index))
					return
				end
			end
		end

		while #selected < amount and #candidates > 0 do
			draw(candidates)
		end
		-- only a pool smaller than the list itself brings an unwanted creature back
		while #selected < amount and #rejected > 0 do
			draw(rejected)
		end
		return selected
	end

	local function experienceToNextLevel(level)
		return (50 * level * level) - (150 * level) + 200
	end

	function rules.calculateWeeklyExperience(level, difficulty, itemTask)
		level = math.max(1, math.floor(api.toFiniteNumber(level, 1)))
		local experience
		if level < 84 then
			experience = math.floor(experienceToNextLevel(level) / 2)
		elseif level <= 100 then
			experience = math.min(math.floor((1994.008 * level) + 0.5), math.floor(experienceToNextLevel(level) / 2))
		elseif level < 1000 then
			experience = math.floor((1994.008 * level) + 0.5)
		else
			experience = math.floor(experienceToNextLevel(level) / 25)
		end

		local settings = difficultySettings(difficulty)
		if not itemTask and settings.weeklyKillCap > 0 then
			experience = math.min(experience, settings.weeklyKillCap)
		end
		return api.clampU32(experience)
	end

	local function refreshWeeklyExperience(player, state)
		local level = playerLevel(player)
		local difficulty = api.normalizeDifficulty(state.weekly.difficulty, api.getDifficultyForLevel(level))
		local killExperience = rules.calculateWeeklyExperience(level, difficulty, false)
		local itemExperience = rules.calculateWeeklyExperience(level, difficulty, true)
		local changed = state.weekly.killExperience ~= killExperience or state.weekly.itemExperience ~= itemExperience
		state.weekly.killExperience = killExperience
		state.weekly.itemExperience = itemExperience
		return changed
	end

	function rules.generateBounty(player, state)
		local difficulty = api.normalizeDifficulty(state.bounty.difficulty, api.getDifficultyForLevel(playerLevel(player)))
		state.bounty.difficulty = difficulty
		local settings = difficultySettings(difficulty)
		local selected = selectBountyEntries(state, difficulty, api.config.bounty.slotCount)
		state.bounty.tasks = {}
		local elite = state.bounty.eliteEnabled == true
		for _, entry in ipairs(selected) do
			local kind, escalated = randomTaskKind((state.bounty.discards or {})[entry.raceId])
			local multiplier = taskMultiplier(kind)
			local required = randomBetween(settings.minimumKills, settings.maximumKills)
			local experience = math.floor(settings.experienceFactor * required) * multiplier
			if elite then
				experience = experience * api.config.elite.experienceMultiplier
			end
			table.insert(state.bounty.tasks, {
				raceId = entry.raceId,
				required = required,
				experience = api.clampU32(experience),
				bountyPoints = api.clampByte(settings.points * multiplier),
				current = 0,
				state = api.taskState.notSelected,
				marker = kind,
				escalated = escalated,
				elite = elite,
				elitePoints = elite and api.clampU16(api.config.elite.points[difficulty] * multiplier) or 0,
			})
		end
		return true
	end

	function rules.ensureBounty(player, state)
		if #state.bounty.tasks > 0 then
			return false
		end
		return rules.generateBounty(player, state)
	end

	local function weeklySlotCounts(state)
		if state.general.weeklyExpansionUnlocked then
			return api.config.weekly.expandedKillSlots, api.config.weekly.expandedItemSlots
		end
		return api.config.weekly.killSlots, api.config.weekly.itemSlots
	end

	local function appendWeeklyKills(state, amount)
		local usedRaceIds = {}
		for _, task in ipairs(state.weekly.kills) do
			usedRaceIds[task.raceId] = true
		end

		local difficulty = api.normalizeDifficulty(state.weekly.difficulty, api.difficulty.beginner)
		local settings = difficultySettings(difficulty)
		for _, entry in
			ipairs(api.catalog.randomUnique(amount, function(candidate)
				return not usedRaceIds[candidate.raceId]
			end, difficulty))
		do
			usedRaceIds[entry.raceId] = true
			table.insert(state.weekly.kills, {
				raceId = entry.raceId,
				required = randomBetween(settings.weeklyKillMinimum, settings.weeklyKillMaximum),
				current = 0,
				completed = false,
			})
		end

		table.sort(state.weekly.kills, function(left, right)
			if left.required == right.required then
				return left.raceId < right.raceId
			end
			return left.required < right.required
		end)
	end

	local function appendWeeklyItems(state, amount)
		local itemPool = {}
		for _, item in ipairs(api.catalog.getWeeklyItems()) do
			local itemId = api.toFiniteNumber(item.id)
			local minimum = api.toFiniteNumber(item.min)
			local maximum = api.toFiniteNumber(item.max)
			if itemId and itemId > 0 and minimum and minimum >= 1 and maximum and maximum >= minimum then
				table.insert(itemPool, item)
			end
		end

		local usedItems = {}
		for _, item in ipairs(state.weekly.items) do
			usedItems[item.itemId] = true
		end

		for _ = 1, amount do
			local available = {}
			for _, candidate in ipairs(itemPool) do
				if not usedItems[candidate.id] then
					table.insert(available, candidate)
				end
			end
			if #available == 0 then
				break
			end

			local item = available[math.random(1, #available)]
			usedItems[item.id] = true
			table.insert(state.weekly.items, {
				index = #state.weekly.items,
				itemId = api.clampU32(item.id),
				required = api.clampU32(randomBetween(item.min, item.max)),
				current = 0,
				completed = false,
			})
		end
	end

	local function refreshWeeklyCompletionTotals(state)
		local killsCompleted = state.weekly.anyCreature and state.weekly.anyCreature.completed and 1 or 0
		for _, task in ipairs(state.weekly.kills) do
			if task.completed then
				killsCompleted = killsCompleted + 1
			end
		end

		local itemsCompleted = 0
		for index, item in ipairs(state.weekly.items) do
			item.index = index - 1
			if item.completed then
				itemsCompleted = itemsCompleted + 1
			end
		end

		state.weekly.killsCompleted = killsCompleted
		state.weekly.itemsCompleted = itemsCompleted
		state.weekly.points = api.getWeeklyPoints(state.weekly.difficulty, killsCompleted, itemsCompleted)
		state.weekly.soulseals = api.clampU32((killsCompleted + itemsCompleted) * api.config.weekly.completionSeals)
	end

	function rules.ensureWeeklyAssignments(player, state)
		if state.weekly.selectionPending then
			return false
		end

		state.weekly.kills = state.weekly.kills or {}
		state.weekly.items = state.weekly.items or {}
		local killSlots, itemSlots = weeklySlotCounts(state)
		local previousKillCount = #state.weekly.kills
		local previousItemCount = #state.weekly.items

		while #state.weekly.kills > killSlots do
			table.remove(state.weekly.kills)
		end
		while #state.weekly.items > itemSlots do
			table.remove(state.weekly.items)
		end

		appendWeeklyKills(state, killSlots - #state.weekly.kills)
		appendWeeklyItems(state, itemSlots - #state.weekly.items)
		refreshWeeklyCompletionTotals(state)
		return previousKillCount ~= #state.weekly.kills or previousItemCount ~= #state.weekly.items
	end

	function rules.generateWeekly(player, state, selectionPending)
		local difficulty = api.normalizeDifficulty(state.weekly.difficulty, api.getDifficultyForLevel(playerLevel(player)))
		state.weekly.difficulty = difficulty
		state.weekly.selectionPending = selectionPending == true
		state.weekly.killsCompleted = 0
		state.weekly.itemsCompleted = 0
		state.weekly.points = 0
		state.weekly.soulseals = 0
		refreshWeeklyExperience(player, state)
		state.weekly.anyCreature = {
			required = api.clampU16((difficulty + 1) * api.config.weekly.baseAnyCreatureKills),
			current = 0,
			completed = false,
		}
		state.weekly.kills = {}
		state.weekly.items = {}

		if selectionPending then
			return true
		end

		rules.ensureWeeklyAssignments(player, state)
		return true
	end

	function rules.ensureWeeklyDeliveries(state)
		if state.weekly.selectionPending or #(state.weekly.items or {}) > 0 then
			return false
		end
		local _, itemSlots = weeklySlotCounts(state)
		appendWeeklyItems(state, itemSlots)
		return #state.weekly.items > 0
	end

	function rules.ensureWeekly(player, state)
		local changed = refreshWeeklyExperience(player, state)
		if state.weekly.selectionPending then
			return changed
		end
		return rules.ensureWeeklyAssignments(player, state) or changed
	end

	function rules.getWeeklyRewardMultiplier(state)
		local completed = math.max(0, (tonumber(state.weekly.killsCompleted) or 0) + (tonumber(state.weekly.itemsCompleted) or 0))
		if completed >= 16 then
			return 8
		end
		if completed >= 12 then
			return 5
		end
		if completed >= 8 then
			return 3
		end
		if completed >= 4 then
			return 2
		end
		return 1
	end

	function rules.getWeeklyRewardPoints(state)
		local basePoints = math.max(0, tonumber(state.weekly.points) or 0)
		return api.clampU32(basePoints * rules.getWeeklyRewardMultiplier(state))
	end

	function rules.finalizeWeekly(player, state)
		local points = rules.getWeeklyRewardPoints(state)
		if points > 0 and player and type(player.addTaskHuntingPoints) == "function" then
			player:addTaskHuntingPoints(points)
		end
		state.general.soulseals = math.max(0, (tonumber(state.general.soulseals) or 0) + (tonumber(state.weekly.soulseals) or 0))
	end

	-- The engine writes "You gained N experience points."; a task reward names the character
	-- and its origin instead, as the official server log does.
	local function addExperienceFrom(player, amount, source)
		if type(player.getExperience) ~= "function" or type(player.sendTextMessage) ~= "function" then
			player:addExperience(amount, true)
			return
		end
		local before = player:getExperience()
		player:addExperience(amount, false)
		-- experience events may change the amount
		local gained = player:getExperience() - before
		if gained <= 0 then
			return
		end
		local text = string.format("%s gained %.0f experience point%s (%s).", player:getName(), gained, gained ~= 1 and "s" or "", source)
		local position = player:getPosition()
		player:sendTextMessage(MESSAGE_EXPERIENCE, text, position, math.min(gained, 2147483647), TEXTCOLOR_WHITE_EXP)
		for _, spectator in ipairs(Game.getSpectators(position, false, true)) do
			if spectator:getId() ~= player:getId() then
				spectator:sendTextMessage(MESSAGE_EXPERIENCE_OTHERS, text, position, math.min(gained, 2147483647), TEXTCOLOR_WHITE_EXP)
			end
		end
	end

	-- Totals shown by the highscores; kept in the players table, outside the player save
	local function addHighscore(player, column, amount)
		local database = rawget(_G, "db")
		amount = math.floor(api.toFiniteNumber(amount, 0))
		if amount <= 0 or type(database) ~= "table" and type(database) ~= "userdata" or type(player.getGuid) ~= "function" then
			return
		end
		database.asyncQuery(string.format("UPDATE `players` SET `%s` = `%s` + %d WHERE `id` = %d", column, column, amount, player:getGuid()))
	end

	-- every finished task of the week, kill or delivery: highscore and achievement
	-- 100 tasks for "Errand Runner"; tasks finished before this rule do not count
	-- killDifficulty: only for the kill tasks, which also count by difficulty
	local function countWeeklyTask(player, killDifficulty)
		addHighscore(player, "weekly_tasks_completed", 1)
		if type(player.addAchievementProgress) == "function" then
			player:addAchievementProgress("Errand Runner", 100)
			player:addAchievementProgress("Workhorse", 500)
			player:addAchievementProgress("Taskaholic", 1000)
			if killDifficulty == api.difficulty.beginner then
				player:addAchievementProgress("Verminbane", 100)
			elseif killDifficulty == api.difficulty.adept then
				player:addAchievementProgress("Monsterhunter", 200)
			elseif killDifficulty then
				player:addAchievementProgress("Taskmaster", 500)
			end
		end
	end

	local function addExperience(player, state, amount, source)
		if amount > 0 and player and type(player.addExperience) == "function" then
			if source then
				addExperienceFrom(player, amount, source)
			else
				player:addExperience(amount, true)
			end
		end
		refreshWeeklyExperience(player, state)
	end

	local function completeWeeklyTask(player, state, task, experience)
		if task.completed then
			return false
		end
		task.current = task.required
		task.completed = true
		state.weekly.points = (state.weekly.points or 0) + difficultySettings(state.weekly.difficulty).weeklyKillPoints
		state.weekly.soulseals = (state.weekly.soulseals or 0) + api.config.weekly.completionSeals
		addExperience(player, state, experience, "Weekly Task")
		countWeeklyTask(player, api.normalizeDifficulty(state.weekly.difficulty, api.difficulty.beginner))
		return true
	end

	function rules.updateWeeklyOnKill(player, state, raceId, isMinion)
		if state.weekly.selectionPending then
			return false, false
		end
		refreshWeeklyExperience(player, state)

		local changed = false
		local iconsChanged = false
		local any = state.weekly.anyCreature
		-- minions of other creatures do not count for "Any Creature"
		if not any.completed and not isMinion then
			any.current = math.min(any.required, (any.current or 0) + 1)
			changed = true
			if any.current >= any.required and any.required > 0 then
				any.completed = true
				state.weekly.killsCompleted = (state.weekly.killsCompleted or 0) + 1
				state.weekly.points = (state.weekly.points or 0) + difficultySettings(state.weekly.difficulty).weeklyKillPoints
				state.weekly.soulseals = (state.weekly.soulseals or 0) + api.config.weekly.completionSeals
				addExperience(player, state, state.weekly.killExperience, "Weekly Task")
				countWeeklyTask(player, api.normalizeDifficulty(state.weekly.difficulty, api.difficulty.beginner))
				api.wire.sendWeeklyTaskAnyCreatureFinished(player)
			end
		end

		for _, task in ipairs(state.weekly.kills) do
			if not task.completed and task.raceId == raceId then
				task.current = math.min(task.required, (task.current or 0) + 1)
				changed = true
				if task.current >= task.required and task.required > 0 then
					if completeWeeklyTask(player, state, task, state.weekly.killExperience) then
						state.weekly.killsCompleted = (state.weekly.killsCompleted or 0) + 1
						iconsChanged = true
						api.wire.sendWeeklyTaskSpecificCreatureFinished(player, task.raceId)
					end
				end
			end
		end
		return changed, iconsChanged
	end

	function rules.updateBountyOnKill(player, state, raceId)
		local task = state.bounty.tasks[1]
		if not task or task.state ~= api.taskState.selected or task.raceId ~= raceId or task.current >= task.required then
			return false, false
		end
		task.current = math.min(task.required, task.current + 1)
		local iconsChanged = false
		if task.current >= task.required then
			task.state = api.taskState.completed
			iconsChanged = true
			api.wire.sendBountyTaskFinished(player, task.raceId)
		end
		return true, iconsChanged
	end

	function rules.syncCreatureIcons(player, state)
		if not player or type(player.setRaceIconOverlay) ~= "function" or type(player.clearRaceIconOverlays) ~= "function" then
			return false
		end

		local changed = false
		if player:clearRaceIconOverlays(api.creatureIcon.bountyTaskMonster) then
			changed = true
		end
		if player:clearRaceIconOverlays(api.creatureIcon.weeklyTaskMonster) then
			changed = true
		end
		if not api.isTaskboardEligible(player) or not state then
			return changed
		end

		local bounty = state.bounty.tasks[1]
		if bounty and bounty.state == api.taskState.selected and bounty.current < bounty.required and player:setRaceIconOverlay(bounty.raceId, api.creatureIcon.bountyTaskMonster) then
			changed = true
		end

		if not state.weekly.selectionPending then
			for _, task in ipairs(state.weekly.kills) do
				if not task.completed and task.current < task.required and player:setRaceIconOverlay(task.raceId, api.creatureIcon.weeklyTaskMonster) then
					changed = true
				end
			end
		end
		return changed
	end

	function rules.onMonsterKilled(player, raceId, monster)
		if not api.isEnabled() or not player or tonumber(raceId) == nil or not api.isTaskboardEligible(player) then
			return
		end
		clearPendingFinalLootBonus(player, monster)
		local isMinion = monster ~= nil and type(monster.getMaster) == "function" and monster:getMaster() ~= nil
		local state, dirty = api.state.ensure(player, false)
		local activeTask = state.bounty.tasks[1]
		local bountyTarget = activeTask and activeTask.state == api.taskState.selected and activeTask.raceId == tonumber(raceId)
		-- asked only for a task target: a monster outside the bestiary (race 0) makes the C++ side
		-- log "Monster race id not exists" on every kill, and pcall does not silence that log
		local function isBestiaryUnlocked()
			if tonumber(raceId) <= 0 or type(player.isMonsterBestiaryUnlocked) ~= "function" then
				return false
			end
			local checked, unlocked = pcall(player.isMonsterBestiaryUnlocked, player, tonumber(raceId))
			return checked and unlocked == true
		end
		if (bountyTarget or isWeeklyTalismanTarget(state, tonumber(raceId))) and hasEquippedTalisman(player) and type(player.addBestiaryKill) == "function" and not isBestiaryUnlocked() then
			local chance = talismanDoubleBestiaryChance(state.upgrades.doubleBestiary)
			if chance > 0 and math.random(1, 100) <= chance then
				local entry = api.catalog.get(raceId)
				if entry then
					player:addBestiaryKill(entry.name, bestiaryKillAmount(player))
					if type(player.sendTextMessage) == "function" then
						player:sendTextMessage(MESSAGE_LOOT, "Your Bounty Talisman's bestiary bonus activated! This kill counted twice.")
					end
				end
			end
		end
		local finishesWeekly = false
		if isWeeklyTalismanTarget(state, tonumber(raceId)) then
			for _, task in ipairs(state.weekly.kills) do
				if task.raceId == tonumber(raceId) and task.current + 1 >= task.required then
					finishesWeekly = true
				end
			end
		end
		if finishesWeekly or (bountyTarget and activeTask.current < activeTask.required and activeTask.current + 1 >= activeTask.required) then
			preserveFinalLootBonus(player, monster, raceId, state)
		end
		local bountyStateBefore = activeTask and activeTask.state
		local completedBefore = state.weekly.killsCompleted
		local bountyChanged, bountyIconsChanged = rules.updateBountyOnKill(player, state, tonumber(raceId))
		local weeklyChanged, weeklyIconsChanged = rules.updateWeeklyOnKill(player, state, tonumber(raceId), isMinion)
		-- writing the whole state costs far more than reading it. All of it is written only
		-- when a task was completed or the load produced something new; a kill that just
		-- adds progress writes its counters
		local completed = (activeTask and activeTask.state ~= bountyStateBefore) or state.weekly.killsCompleted ~= completedBefore
		if dirty or completed then
			api.state.save(player, state)
		elseif bountyChanged or weeklyChanged then
			if not api.state.saveKillProgress(player, state, tonumber(raceId), bountyChanged) then
				api.state.save(player, state)
			end
		end
		if bountyIconsChanged or weeklyIconsChanged then
			local iconsChanged = rules.syncCreatureIcons(player, state)
			if iconsChanged and type(player.refreshVisibleCreatureIcons) == "function" then
				player:refreshVisibleCreatureIcons()
			end
		end
		if bountyChanged and api.wire and api.supportsOfficialTaskboard(player) then
			api.wire.sendBounty(player, state)
		end
		if weeklyChanged and api.wire and api.supportsOfficialTaskboard(player) then
			api.wire.sendWeekly(player, state)
		end
	end

	function rules.selectBounty(state, clientIndex)
		local index = (tonumber(clientIndex) or -1) + 1
		local task = state.bounty.tasks[index]
		if not task or task.state ~= api.taskState.notSelected then
			return false
		end
		for other, entry in ipairs(state.bounty.tasks) do
			if other ~= index then
				countDiscard(state, entry.raceId)
			end
		end
		-- taking a special task brings the chances of that creature back to the start
		if (task.marker or api.taskKind.normal) ~= api.taskKind.normal and state.bounty.discards then
			state.bounty.discards[task.raceId] = nil
		end
		task.state = api.taskState.selected
		state.bounty.tasks = { task }
		return true
	end

	-- Elite Bounty Points, plus the same amount of Dust for premium accounts, up to the
	-- character's Dust limit
	local function grantEliteRewards(player, state, amount)
		if amount <= 0 then
			return
		end
		state.general.elitePoints = api.clampU32((state.general.elitePoints or 0) + amount)
		if type(player.isPremium) ~= "function" or not player:isPremium() or type(player.addForgeDusts) ~= "function" then
			return
		end
		local dust = amount
		if type(player.getForgeDusts) == "function" and type(player.getForgeDustLevel) == "function" then
			dust = math.min(dust, math.max(0, player:getForgeDustLevel() - player:getForgeDusts()))
		end
		if dust > 0 then
			player:addForgeDusts(dust)
		end
	end

	function rules.claimBounty(player, state)
		local task = state.bounty.tasks[1]
		if not task or task.state ~= api.taskState.completed then
			return false
		end
		-- Anniversary Calendar: temporary Bounty Task XP bonus
		local bountyExperience = task.experience
		local calendar = rawget(_G, "AnniversaryCalendar")
		if calendar and type(calendar.getBuffPercent) == "function" then
			local ok, percent = pcall(calendar.getBuffPercent, player, "bounty-xp")
			if ok and (tonumber(percent) or 0) > 0 then
				bountyExperience = math.floor(bountyExperience * (1 + percent / 100))
			end
		end
		addExperience(player, state, bountyExperience)
		addHighscore(player, "bounty_points_earned", task.bountyPoints)
		if type(player.addAchievementProgress) == "function" then
			player:addAchievementProgress("Pest Control", 10000)
		end
		state.general.bountyPoints = math.max(0, (state.general.bountyPoints or 0) + task.bountyPoints)
		state.bounty.dailyRerolls = math.min(api.getRerollLimit(state), (state.bounty.dailyRerolls or 0) + 1)
		if task.elite then
			grantEliteRewards(player, state, task.elitePoints or 0)
		end
		rules.generateBounty(player, state)
		return true
	end

	function rules.rerollBounty(player, state)
		local tasks = state.bounty.tasks or {}
		if (state.bounty.dailyRerolls or 0) <= 0 or #tasks == 0 then
			return false
		end
		-- An active task may be abandoned. A completed one still holds its reward.
		for _, task in ipairs(tasks) do
			if task.state == api.taskState.completed then
				return false
			end
		end
		state.bounty.dailyRerolls = state.bounty.dailyRerolls - 1
		for _, task in ipairs(tasks) do
			if task.state == api.taskState.notSelected then
				countDiscard(state, task.raceId)
			end
		end
		rules.generateBounty(player, state)
		return true
	end

	function rules.getRerollState(state)
		if state.bounty.dailyRerolls >= api.getRerollLimit(state) then
			return api.rerollState.limitReached
		end
		-- one token a day: free again after each server save
		if (state.bounty.lastRerollClaim or 0) >= api.getLastServerSave(os.time()) then
			return api.rerollState.claimed
		end
		return api.rerollState.available
	end

	function rules.claimDailyReroll(state)
		if rules.getRerollState(state) ~= api.rerollState.available then
			return false
		end
		state.bounty.dailyRerolls = math.min(api.getRerollLimit(state), (state.bounty.dailyRerolls or 0) + 1)
		state.bounty.lastRerollClaim = os.time()
		return true
	end

	function rules.chooseBountyDifficulty(player, state, difficulty)
		difficulty = api.normalizeDifficulty(difficulty, -1)
		if difficulty < api.difficulty.beginner or difficulty > api.getDifficultyForLevel(playerLevel(player)) then
			return false
		end
		-- Only remembered: the next list (reroll or claimed task) uses it
		state.bounty.difficulty = difficulty
		return true
	end

	function rules.chooseWeeklyDifficulty(player, state, difficulty)
		if not state.weekly.selectionPending then
			return false
		end
		difficulty = api.normalizeDifficulty(difficulty, -1)
		if difficulty < api.difficulty.beginner or difficulty > api.getDifficultyForLevel(playerLevel(player)) then
			return false
		end
		state.weekly.difficulty = difficulty
		return rules.generateWeekly(player, state, false)
	end

	local upgradeKeys = { "damage", "lifeLeech", "moreLoot", "doubleBestiary" }
	function rules.upgradeTalisman(state, upgradeType)
		local key = upgradeKeys[(tonumber(upgradeType) or -1) + 1]
		if not key then
			return false
		end
		local level = state.upgrades[key] or 0
		if level >= api.config.upgrades.maxLevel then
			return false
		end
		local cost = api.getUpgradeCost(level)
		if (state.general.bountyPoints or 0) < cost then
			return false
		end
		state.general.bountyPoints = state.general.bountyPoints - cost
		state.upgrades[key] = level + 1
		return true
	end

	local function preferenceAt(state, clientIndex)
		local index = (tonumber(clientIndex) or -1) + 1
		return state.bounty.preferences[index], index
	end

	function rules.unlockPreference(state)
		for index, preference in ipairs(state.bounty.preferences) do
			if not preference.unlocked then
				local cost = math.max(0, index - 1) * api.config.bounty.preferenceUnlockBaseCost
				if (state.general.bountyPoints or 0) < cost then
					return false
				end
				state.general.bountyPoints = state.general.bountyPoints - cost
				preference.unlocked = true
				return true
			end
		end
		return false
	end

	function rules.clearPreference(state, clientIndex, preferred)
		local preference = preferenceAt(state, clientIndex)
		if not preference or not preference.unlocked then
			return false
		end
		local key = preferred and "preferredRace" or "unwantedRace"
		if (preference[key] or 0) == 0 or (state.general.bountyPoints or 0) < api.config.bounty.preferenceClearCost then
			return false
		end
		state.general.bountyPoints = state.general.bountyPoints - api.config.bounty.preferenceClearCost
		preference[key] = 0
		return true
	end

	-- A creature can be listed only if some difficulty can roll it (Bestiary stars)
	local function isRollableRace(raceId)
		local entry = api.catalog.get(raceId)
		if not entry then
			return false
		end
		for _, settings in pairs(api.config.bounty.difficulties) do
			if entry.stars >= settings.minimumStars and entry.stars <= settings.maximumStars then
				return true
			end
		end
		return false
	end

	function rules.getRollableRaceIds()
		local raceIds = {}
		for _, raceId in ipairs(api.catalog.getRaceIds()) do
			if isRollableRace(raceId) then
				table.insert(raceIds, raceId)
			end
		end
		return raceIds
	end

	function rules.assignPreference(state, clientIndex, raceId, preferred)
		local preference = preferenceAt(state, clientIndex)
		if not preference or not preference.unlocked or not isRollableRace(raceId) then
			return false
		end
		local key = preferred and "preferredRace" or "unwantedRace"
		-- an assigned creature leaves only by clearing it, which costs Bounty Points
		if (preference[key] or 0) ~= 0 then
			return false
		end
		-- each creature is in one place only: not twice, not preferred and unwanted at once
		local race = api.clampU16(raceId)
		for _, other in ipairs(state.bounty.preferences) do
			if (other.preferredRace or 0) == race or (other.unwantedRace or 0) == race then
				return false
			end
		end
		preference[key] = race
		return true
	end

	function rules.getWeeklyItemAvailability(player, item)
		local itemId = tonumber(item and item.itemId) or 0
		if itemId <= 0 then
			return 0, 0, 0
		end
		local inventory = type(player.getItemCount) == "function" and (player:getItemCount(itemId, -1, true, true) or 0) or 0
		local stash = type(player.getStashItemCount) == "function" and (player:getStashItemCount(itemId) or 0) or 0
		return math.max(0, inventory), math.max(0, stash), math.max(0, inventory + stash)
	end

	function rules.deliverWeeklyItem(player, state, clientIndex)
		if state.weekly.selectionPending then
			return false
		end
		refreshWeeklyExperience(player, state)
		local item = state.weekly.items[(tonumber(clientIndex) or -1) + 1]
		if not item or item.completed then
			return false
		end
		local inventory, stash, total = rules.getWeeklyItemAvailability(player, item)
		if total < item.required then
			return false
		end

		local fromInventory = math.min(inventory, item.required)
		local fromStash = item.required - fromInventory
		if fromInventory > 0 and type(player.removeItem) ~= "function" then
			return false
		end
		if fromStash > 0 and (type(player.removeStashItem) ~= "function" or (fromInventory > 0 and type(player.addItemStash) ~= "function")) then
			return false
		end
		if fromStash > 0 and not player:removeStashItem(item.itemId, fromStash) then
			return false
		end
		if fromInventory > 0 and not player:removeItem(item.itemId, fromInventory, -1, true, true) then
			if fromStash > 0 then
				player:addItemStash(item.itemId, fromStash)
			end
			return false
		end

		item.current = item.required
		item.completed = true
		state.weekly.itemsCompleted = (state.weekly.itemsCompleted or 0) + 1
		state.weekly.points = (state.weekly.points or 0) + api.config.weekly.itemCompletionPoints
		state.weekly.soulseals = (state.weekly.soulseals or 0) + api.config.weekly.completionSeals
		addExperience(player, state, state.weekly.itemExperience, "Weekly Task")
		countWeeklyTask(player)
		return true
	end

	local function getTaskPoints(player)
		if player and type(player.getTaskHuntingPoints) == "function" then
			return math.max(0, tonumber(player:getTaskHuntingPoints()) or 0)
		end
		return 0
	end

	-- a positive amount is always the refund of a purchase: it stops counting as invested (titles)
	local function changeTaskPoints(player, amount)
		if amount > 0 and type(player.addTaskHuntingPoints) == "function" then
			local result = player:addTaskHuntingPoints(amount, true)
			return result ~= nil and result ~= false
		end
		if amount < 0 and type(player.removeTaskHuntingPoints) == "function" then
			return player:removeTaskHuntingPoints(-amount) == true
		end
		return amount == 0
	end

	local function storeInboxWithSlots(player, slotsNeeded)
		if not player or type(player.getStoreInbox) ~= "function" then
			return nil
		end
		local inbox = player:getStoreInbox()
		if not inbox or type(inbox.getItems) ~= "function" or type(inbox.getMaxCapacity) ~= "function" or type(inbox.addItemEx) ~= "function" then
			return nil
		end

		local items = inbox:getItems()
		local capacity = tonumber(inbox:getMaxCapacity()) or 0
		if type(items) ~= "table" or capacity < (#items + slotsNeeded) then
			return nil
		end
		return inbox
	end

	local function storeTimestamp()
		local clock = rawget(_G, "systemTime")
		return type(clock) == "function" and clock() or os.time()
	end

	local function markStoreItem(item, player)
		if type(item.setOwner) == "function" then
			item:setOwner(player)
		end
		local storeAttribute = rawget(_G, "ITEM_ATTRIBUTE_STORE")
		if storeAttribute ~= nil and type(item.setAttribute) == "function" then
			item:setAttribute(storeAttribute, storeTimestamp())
		end
	end

	local function decorationName(offer, itemId)
		local itemTypeFactory = rawget(_G, "ItemType")
		if type(itemTypeFactory) == "function" then
			local ok, itemType = pcall(itemTypeFactory, itemId)
			if ok and itemType and type(itemType.getName) == "function" then
				local nameOk, name = pcall(itemType.getName, itemType)
				if nameOk and type(name) == "string" and name ~= "" then
					return name
				end
			end
		end
		return tostring(offer.name or itemId)
	end

	local function removeStoreReward(item)
		if type(item.remove) == "function" then
			item:remove()
		end
	end

	local function createStoreReward(player, offer, wrappedItemId)
		local game = rawget(_G, "Game")
		if type(game) ~= "table" or type(game.createItem) ~= "function" then
			return nil
		end

		local itemId = wrappedItemId and rawget(_G, "ITEM_DECORATION_KIT") or tonumber(offer.id)
		if not itemId or itemId <= 0 then
			return nil
		end
		local item = game.createItem(itemId, 1)
		if not item then
			return nil
		end
		markStoreItem(item, player)

		if wrappedItemId then
			if type(item.setCustomAttribute) ~= "function" then
				removeStoreReward(item)
				return nil
			end
			item:setCustomAttribute("unWrapId", wrappedItemId)
			local descriptionAttribute = rawget(_G, "ITEM_ATTRIBUTE_DESCRIPTION")
			if descriptionAttribute ~= nil and type(item.setAttribute) == "function" then
				item:setAttribute(descriptionAttribute, "Unwrap this kit in your own house to create a <" .. decorationName(offer, wrappedItemId) .. ">.")
			end
		end
		return item
	end

	local function rollbackStoreRewards(items)
		for index = #items, 1, -1 do
			removeStoreReward(items[index])
		end
	end

	local function deliverStoreRewards(player, offer)
		local wrappedItemIds
		if offer.kind == api.offerKind.decoration then
			local primaryId = tonumber(offer.id)
			if not primaryId or primaryId <= 0 then
				return false
			end
			wrappedItemIds = { primaryId }
			local secondaryId = tonumber(offer.secondId)
			if secondaryId and secondaryId > 0 then
				table.insert(wrappedItemIds, secondaryId)
			end
		else
			wrappedItemIds = { false }
		end

		local inbox = storeInboxWithSlots(player, #wrappedItemIds)
		if not inbox then
			return false
		end
		local rewards = {}
		for _, wrappedItemId in ipairs(wrappedItemIds) do
			local item = createStoreReward(player, offer, wrappedItemId or nil)
			if not item then
				rollbackStoreRewards(rewards)
				return false
			end
			table.insert(rewards, item)
		end

		local wherever = rawget(_G, "INDEX_WHEREEVER") or -1
		local noLimit = rawget(_G, "FLAG_NOLIMIT") or 0
		local noError = rawget(_G, "RETURNVALUE_NOERROR") or 0
		for _, item in ipairs(rewards) do
			if inbox:addItemEx(item, wherever, noLimit) ~= noError then
				rollbackStoreRewards(rewards)
				return false
			end
		end
		if type(player.sendUpdateContainer) == "function" then
			player:sendUpdateContainer(inbox)
		end
		return true
	end

	local function outfitOwnership(state, offer)
		local outfit = api.getOutfitOfferData(offer)
		if not outfit then
			return nil, nil
		end
		state.general.shopOutfits = state.general.shopOutfits or {}
		local ownership = state.general.shopOutfits[outfit.key]
		if not ownership then
			ownership = { base = false, addon1 = false, addon2 = false }
			state.general.shopOutfits[outfit.key] = ownership
		end
		return ownership, outfit
	end

	local function syncOutfitOwnership(player, state, offer)
		local ownership, outfit = outfitOwnership(state, offer)
		if not ownership or type(player.hasOutfit) ~= "function" then
			return false
		end
		local lookType = api.getOutfitLookType(player, offer)
		if not lookType then
			return false
		end

		local changed = false
		for addon, key in pairs({ [0] = "base", [1] = "addon1", [2] = "addon2" }) do
			if not ownership[key] and player:hasOutfit(lookType, addon) then
				ownership[key] = true
				changed = true
			end
		end
		return changed
	end

	function rules.syncShopOutfitOwnership(player, state)
		local changed = false
		for index = 1, api.getShopOfferCount() do
			local offer = api.config.shopOffers[index]
			if offer.kind == api.offerKind.outfit and syncOutfitOwnership(player, state, offer) then
				changed = true
			end
		end
		return changed
	end

	function rules.getShopOfferState(player, state, offer)
		local price = api.getShopOfferPrice(offer)
		if price == nil then
			return api.offerState.notAvailable
		end
		if offer.kind == api.offerKind.mount then
			local mountId = offer.mountId or offer.id
			if type(player.hasMount) ~= "function" or not player:hasMount(mountId) then
				return getTaskPoints(player) >= price and api.offerState.available or api.offerState.notEnoughPoints
			end
			return api.offerState.bought
		end
		if offer.kind == api.offerKind.outfit then
			local ownership, outfit = outfitOwnership(state, offer)
			if not ownership or not outfit then
				return api.offerState.notAvailable
			end
			syncOutfitOwnership(player, state, offer)
			if outfit.addon > 0 and not ownership.base then
				return api.offerState.requiresBaseOutfit
			end
			local ownershipKey = outfit.addon == 0 and "base" or "addon" .. outfit.addon
			if ownership[ownershipKey] then
				return api.offerState.bought
			end
			return getTaskPoints(player) >= price and api.offerState.available or api.offerState.notEnoughPoints
		end
		if getTaskPoints(player) < price then
			return api.offerState.notEnoughPoints
		end
		return api.offerState.available
	end

	local function grantOffer(player, state, offer)
		if offer.kind == api.offerKind.item or offer.kind == api.offerKind.decoration then
			return deliverStoreRewards(player, offer)
		end
		if offer.kind == api.offerKind.mount then
			return type(player.addMount) == "function" and player:addMount(offer.mountId or offer.id) == true
		end
		if offer.kind == api.offerKind.outfit then
			local ownership, outfit = outfitOwnership(state, offer)
			if not ownership or not outfit then
				return false
			end
			local method = outfit.addon == 0 and player.addOutfit or player.addOutfitAddon
			if type(method) ~= "function" then
				return false
			end

			local delivered = {}
			for _, lookType in ipairs({ outfit.male, outfit.female }) do
				if not delivered[lookType] then
					if method(player, lookType, outfit.addon) ~= true then
						return false
					end
					delivered[lookType] = true
				end
			end
			ownership.base = true
			if outfit.addon > 0 then
				ownership["addon" .. outfit.addon] = true
			end
			return true
		end
		return false
	end

	function rules.purchaseShopOffer(player, state, clientIndex)
		local index = tonumber(clientIndex) or -1
		local offers = api.config.shopOffers or {}
		local offerCount = api.getShopOfferCount()
		if index == offerCount then
			state.wheel.multiplier = api.normalizeWheelMultiplier(state.wheel.multiplier)
			state.wheel.price = api.getWheelPrice(state.wheel.multiplier)
			if state.wheel.multiplier > api.config.wheel.maximumMultiplier or getTaskPoints(player) < state.wheel.price then
				return false
			end
			if not changeTaskPoints(player, -state.wheel.price) then
				return false
			end
			state.wheel.multiplier = state.wheel.multiplier + 1
			state.wheel.price = api.getWheelPrice(state.wheel.multiplier)
			return true
		end

		-- 15.40: the Elite offers come after the Wheel one (promotion, talisman, reroll limit)
		local eliteNames = { "promotion", "talisman", "rerollLimit" }
		local eliteName = eliteNames[index - offerCount]
		if eliteName and api.supportsTaskboard1540(player) then
			return rules.buyEliteOffer(state, eliteName)
		end

		if index < 0 or index >= offerCount then
			return false
		end
		local offer = offers[index + 1]
		if not offer or rules.getShopOfferState(player, state, offer) ~= api.offerState.available then
			return false
		end
		local price = api.getShopOfferPrice(offer)
		if price == nil or not changeTaskPoints(player, -price) then
			return false
		end
		if grantOffer(player, state, offer) then
			return true
		end
		if not changeTaskPoints(player, price) then
			local runtimeLogger = rawget(_G, "logger")
			if type(runtimeLogger) == "table" and type(runtimeLogger.error) == "function" then
				runtimeLogger.error("[Taskboard] failed to refund {} task hunting points to {}", price, player:getName())
			end
		end
		return false
	end

	-- Elite Bounty Points of a task, from the difficulty it was generated with (the chosen
	-- one may have changed since, which only applies to the next list)
	local function elitePointsOf(task)
		local multiplier = taskMultiplier(task.marker)
		for difficulty, settings in pairs(api.config.bounty.difficulties) do
			if settings.points * multiplier == task.bountyPoints then
				return api.clampU16(api.config.elite.points[difficulty] * multiplier)
			end
		end
		return 0
	end

	-- As in the official client, the box converts the tasks still on offer right away; a
	-- task already taken keeps what it was taken with
	function rules.setElite(state, enabled)
		state.bounty.eliteEnabled = enabled == true
		rules.applyElite(state)
		return true
	end

	-- Keeps the offered tasks in step with the box, also for a list stored before it was
	-- ticked
	function rules.applyElite(state)
		local enabled = state.bounty.eliteEnabled == true
		local factor = api.config.elite.experienceMultiplier
		for _, task in ipairs(state.bounty.tasks or {}) do
			if task.state == api.taskState.notSelected and (task.elite == true) ~= enabled then
				task.elite = enabled
				task.experience = api.clampU32(math.floor(enabled and task.experience * factor or task.experience / factor))
				task.elitePoints = enabled and elitePointsOf(task) or 0
			end
		end
	end

	-- Offers paid with Elite Bounty Points
	function rules.getEliteOffers(state)
		local shop = api.config.eliteShop
		local bought = math.max(0, (state.eliteWheel.multiplier or 1) - 1)
		return {
			promotion = {
				bought = math.min(bought, shop.promotionLimit),
				limit = shop.promotionLimit,
				price = api.getWheelPrice(state.eliteWheel.multiplier),
				soldOut = bought >= shop.promotionLimit,
			},
			talisman = { price = shop.weeklyTalismanPrice, soldOut = state.general.weeklyTalismanUpgrade == true },
			rerollLimit = { price = shop.rerollLimitPrice, soldOut = state.general.rerollLimitUpgrade == true },
		}
	end

	function rules.buyEliteOffer(state, name)
		local offer = rules.getEliteOffers(state)[name]
		if not offer or offer.soldOut or (state.general.elitePoints or 0) < offer.price then
			return false
		end
		state.general.elitePoints = state.general.elitePoints - offer.price
		if name == "promotion" then
			state.eliteWheel.multiplier = state.eliteWheel.multiplier + 1
		elseif name == "talisman" then
			state.general.weeklyTalismanUpgrade = true
		else
			state.general.rerollLimitUpgrade = true
		end
		return true
	end

	-- The talisman loot bonus does not stack with the Gut charm on the same creature
	local function hasGutCharmOn(player, raceId)
		local gut = rawget(_G, "CHARM_GUT")
		if not gut or type(player.getCharmMonsterType) ~= "function" then
			return false
		end
		local monsterType = player:getCharmMonsterType(gut)
		return monsterType ~= nil and tonumber(monsterType:raceId()) == tonumber(raceId)
	end

	function rules.getLootBonus(player, monster)
		if not player or not monster or not hasEquippedTalisman(player) then
			return 0
		end
		local monsterType = type(monster.getType) == "function" and monster:getType() or monster
		local raceId = monsterType and type(monsterType.raceId) == "function" and monsterType:raceId() or monster.raceId
		if hasGutCharmOn(player, raceId) then
			return 0
		end
		local upgrades = talismanUpgrades(player, tonumber(raceId))
		if not upgrades then
			return takeFinalLootBonus(player, monster, raceId)
		end
		local level = upgrades.moreLoot
		return talismanPercent(level) / 100
	end

	local function activeTalismanUpgrades(player, target)
		if not player or not target or not hasEquippedTalisman(player) or type(target.getType) ~= "function" then
			return nil
		end
		local monsterType = target:getType()
		local raceId = monsterType and type(monsterType.raceId) == "function" and monsterType:raceId() or 0
		return talismanUpgrades(player, raceId)
	end

	function rules.getDamageBonus(player, target)
		local upgrades = activeTalismanUpgrades(player, target)
		if not upgrades then
			return 0
		end
		if math.random(1, 100) <= percentage(api.config.talisman.damageActivationChance) then
			return talismanPercent(upgrades.damage)
		end
		return 0
	end

	function rules.getLifeLeechBonus(player, target)
		local upgrades = activeTalismanUpgrades(player, target)
		if not upgrades then
			return 0
		end
		if math.random(1, 100) <= percentage(api.config.talisman.lifeLeechActivationChance) then
			return talismanPercent(upgrades.lifeLeech)
		end
		return 0
	end

	local function raceOf(creature)
		if not creature or type(creature.getType) ~= "function" then
			return 0
		end
		local monsterType = creature:getType()
		return monsterType and type(monsterType.raceId) == "function" and monsterType:raceId() or 0
	end

	-- True while the creature is the target of the player's active elite task. Called for
	-- every hit, so it reads only the stored task instead of the whole state.
	function rules.isEliteTarget(player, monster)
		if not api.isEnabled() or not player or type(player.kv) ~= "function" then
			return false
		end
		local task = player:kv():scoped(api.config.stateScope):scoped("bounty"):scoped("task-0")
		if task:get("elite") ~= true or task:get("state") ~= api.taskState.selected then
			return false
		end
		return task:get("race-id") == raceOf(monster)
	end

	function rules.getCombatBonuses(player, target)
		return rules.getDamageBonus(player, target), rules.getLifeLeechBonus(player, target)
	end
end
