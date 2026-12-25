-- A Piece of Cake: numbers, progress and mission. The world side (golems, machines, bridge, cake) is in
-- scripts/world_changes/piece_of_cake.lua and the bakers are npcs. From the wiki:
-- * first stage: every hour cake golems raid five cities. 200 sugary substances have to be given to the bakers and 200 golems lured
--   into the machines. Every 10 minutes the server checks it, and builds the bridge south of Cormaya.
-- * second stage: a cake of four layers. Every 30 minutes a layer that was eaten makes way for the next one, or it grows again.
-- * after the next server save Brutus The Baker gives a mission, and for seven days everybody regenerates 25% faster and premium
--   players get 50% more experience.
PieceOfCake = PieceOfCake or {}

PieceOfCake.config = {
	monster = "Cake Golem",
	substance = 12143,
	-- Lower these three numbers for a world with few players
	needed = { mass = 200, base = 200 },
	layerShare = 1.0, -- part of the layer that has to be eaten (1.0 = all of its 1047 pieces, about 87 hungry players)
	golemsPerCity = 20, -- ASSUMED(15.40)

	layers = 4,
	checkTime = 10 * 60, -- seconds
	roundTime = 30 * 60, -- seconds
	biteFood = 4 * 60, -- seconds of food of a bite
	maxFood = 20 * 60, -- seconds
	rewardTime = 7 * 24 * 60 * 60, -- seconds
	premiumExperience = 1.5,
	regenerationSlower = 4, -- the bonus adds the same amount every fourth time: 25%

	-- "grille" are the tiles where the golems vanish: from, to
	cities = {
		{ name = "Carlin", baker = "Benny The Baker", grille = { Position(32343, 31822, 7), Position(32345, 31823, 7) }, npc = Position(32342, 31822, 7), book = Position(32347, 31822, 7) },
		{ name = "Thais", baker = "Biff The Baker", grille = { Position(32347, 32275, 7), Position(32349, 32276, 7) }, npc = Position(32346, 32275, 7), book = Position(32351, 32275, 7) },
		{ name = "Edron", baker = "Brian The Baker", grille = { Position(33248, 31802, 7), Position(33250, 31803, 7) }, npc = Position(33247, 31802, 7), book = Position(33252, 31802, 7) },
		{ name = "Darashia", baker = "Balduin The Baker", grille = { Position(33192, 32397, 7), Position(33194, 32398, 7) }, npc = Position(33190, 32397, 7), book = Position(33195, 32397, 7) },
		{ name = "Liberty Bay", baker = "Billy The Baker", grille = { Position(32374, 32800, 7), Position(32376, 32801, 7) }, npc = Position(32373, 32800, 7), book = Position(32378, 32800, 7) },
	},
	brutus = Position(33304, 32063, 7),
	rewards = { cabinet = 14756, backpack = 20347, tapestry = 20350 },
	cupcakes = { blueberry = 28484, strawberry = 28485, lemon = 28486 },
}

local config = PieceOfCake.config

local function storage()
	return kv.scoped("piece-of-cake")
end

local function number(key)
	return tonumber(storage():get(key)) or 0
end

function PieceOfCake.getEdition()
	return number("edition")
end

-- kind "mass" or "base"
function PieceOfCake.getProgress(kind)
	return number(kind)
end

function PieceOfCake.add(kind, amount)
	storage():set(kind, number(kind) + amount)
end

function PieceOfCake.hasBridge()
	return storage():get("bridge") == true
end

function PieceOfCake.setBridge()
	storage():set("bridge", true)
end

function PieceOfCake.getEatenLayers()
	return number("layer")
end

function PieceOfCake.setEatenLayers(layers)
	storage():set("layer", layers)
end

function PieceOfCake.isFinished()
	return PieceOfCake.getEatenLayers() >= config.layers
end

-- Called while the event is on: a new edition begins when the last one was not seen for some days
function PieceOfCake.keepEdition(now)
	local store = storage()
	if now - number("last-seen") > 3 * 24 * 60 * 60 then
		store:set("edition", PieceOfCake.getEdition() + 1)
		store:set("mass", 0)
		store:set("base", 0)
		store:set("bridge", false)
		store:set("layer", 0)
		store:set("reward-until", 0)
	end
	store:set("last-seen", now)
end

-- Called at the start of the server, which is the server save: starts the reward of a finished cake once
---@return boolean the world has the reward now
function PieceOfCake.updateReward(now)
	if PieceOfCake.isFinished() and number("reward-until") == 0 and now - number("last-seen") < config.rewardTime then
		storage():set("reward-until", now + config.rewardTime)
	end
	PieceOfCake.reward = now < number("reward-until")
	return PieceOfCake.reward
end

function PieceOfCake.getExperienceFactor(player)
	return PieceOfCake.reward and player:isPremium() and config.premiumExperience or 1
end

-- ---------------------------------------------------------------- mission of Brutus

local function playerStorage(player)
	return player:kv():scoped("piece-of-cake"):scoped(tostring(PieceOfCake.getEdition()))
end

-- The player stepped on the base of the eaten cake
---@return boolean he has new cake mass on him
function PieceOfCake.stickMass(player)
	local store = playerStorage(player)
	if not PieceOfCake.isFinished() or store:get("stuck") then
		return false
	end
	store:set("stuck", true)
	return true
end

-- The player stepped into the machine of a city
---@return number|nil machines fed so far, nil when nothing happened
function PieceOfCake.feedMachine(player, cityName)
	local store = playerStorage(player)
	if not store:get("stuck") or store:get(cityName) then
		return nil
	end
	store:set("stuck", false)
	store:set(cityName, true)
	return PieceOfCake.countMachines(player)
end

function PieceOfCake.countMachines(player)
	local store, count = playerStorage(player), 0
	for _, city in ipairs(config.cities) do
		if store:get(city.name) then
			count = count + 1
		end
	end
	return count
end

-- kind "rewards" or "cupcakes"
---@return string "ok", "mission", "claimed" or "room"
function PieceOfCake.claim(player, kind, choice)
	local store = playerStorage(player)
	if PieceOfCake.countMachines(player) < #config.cities then
		return "mission"
	elseif store:get(kind) then
		return "claimed"
	elseif not player:addItem(config[kind][choice], 1, false) then
		return "room"
	end
	store:set(kind, true)
	return "ok"
end

-- ---------------------------------------------------------------- npcs

-- Handlers that every npc of the event has
---@return table keywordHandler, table npcHandler
function PieceOfCake.setupNpc(npcType)
	local keywordHandler = KeywordHandler:new()
	local npcHandler = NpcHandler:new(keywordHandler)
	npcType.onThink = function(npc, interval)
		npcHandler:onThink(npc, interval)
	end
	npcType.onAppear = function(npc, creature)
		npcHandler:onAppear(npc, creature)
	end
	npcType.onDisappear = function(npc, creature)
		npcHandler:onDisappear(npc, creature)
	end
	npcType.onMove = function(npc, creature, fromPosition, toPosition)
		npcHandler:onMove(npc, creature, fromPosition, toPosition)
	end
	npcType.onSay = function(npc, creature, type, message)
		npcHandler:onSay(npc, creature, type, message)
	end
	npcType.onCloseChannel = function(npc, creature)
		npcHandler:onCloseChannel(npc, creature)
	end
	return keywordHandler, npcHandler
end

-- One of the five bakers of the cities. The wiki tells that "mass" and "base" answer how much was delivered;
-- ASSUMED(15.40): the wording, the clothes and that the substances are handed over with "deliver"
function PieceOfCake.registerBaker(name)
	local npcType = Game.createNpcType(name)
	local npcConfig = {
		name = name,
		description = name,
		health = 100,
		maxHealth = 100,
		walkInterval = 0,
		walkRadius = 0,
		outfit = { lookType = 128, lookHead = 0, lookBody = 0, lookLegs = 0, lookFeet = 114, lookAddons = 0 },
		flags = { floorchange = false },
	}
	local keywordHandler, npcHandler = PieceOfCake.setupNpc(npcType)

	npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, function(npc, creature, type, message)
		local player = Player(creature)
		if not player or not npcHandler:checkInteraction(npc, creature) then
			return false
		end
		local answer
		if MsgContains(message, "deliver") or MsgContains(message, "substance") then
			local amount = player:getItemCount(config.substance)
			if amount == 0 then
				answer = "You do not have any sweet and sugary substance. Slay the cake golems to get some!"
			elseif PieceOfCake.hasBridge() then
				answer = "Thank you, but the bridge is already built. We have all the mass we need."
			elseif player:removeItem(config.substance, amount) then
				PieceOfCake.add("mass", amount)
				player:addAchievement("I Did My Part")
				answer = string.format("Thank you! These %d will help to hold the bridge together.", amount)
			end
		elseif MsgContains(message, "mass") then
			answer = string.format("So far %d of the %d sugary substances we need were delivered. You can {deliver} yours to me.", PieceOfCake.getProgress("mass"), config.needed.mass)
		elseif MsgContains(message, "base") then
			answer = string.format("So far %d of the %d cake golems we need were lured into the machines.", PieceOfCake.getProgress("base"), config.needed.base)
		end
		if answer then
			npcHandler:say(answer, npc, creature)
		end
		return true
	end)

	local function answer(words, text)
		for _, word in ipairs(words) do
			keywordHandler:addKeyword({ word }, StdModule.say, { npcHandler = npcHandler, text = text })
		end
	end
	answer({ "name" }, string.format("I am %s.", name))
	answer({ "job" }, "I'm a member of the Magic Bakery Alliance. I look after this cake extraction machine.")
	answer({ "golem" }, "Slay them for the sugary {mass}, but also lure them into the machine. That is how we get the {base} material.")
	answer({ "machine", "extract" }, "Lead the cake golems over the grille and the machine does the rest.")
	answer({ "bridge", "help" }, "We need a lot of sugary {mass} and of {base} material to build a bridge from Cormaya to Cake Keep Isle.")

	npcHandler:setMessage(MESSAGE_GREET, "Hello, |PLAYERNAME|! The cake golems are here again. Do you want to {help} us with the {bridge}?")
	npcHandler:setMessage(MESSAGE_FAREWELL, "Good bye.")
	npcHandler:setMessage(MESSAGE_WALKAWAY, "Good bye.")
	npcHandler:addModule(FocusModule:new(), name, true, true, true)
	npcType:register(npcConfig)
end
