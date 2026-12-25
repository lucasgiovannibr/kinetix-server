-- The Colours of Magic: rules, points and world reward. The world side (start, end, items) is in
-- scripts/world_changes/colours_of_magic.lua and the three fans are npcs. From the wiki:
-- * creatures drop envelopes with one of three powders. A player uses a powder on himself, once, and is marked with its colour;
--   the rest of it is used on a marked player of another colour, and the user joins the wizard of the two colours mixed.
--   A player who joined a wizard cannot be painted any more.
-- * the wizard with more followers at the end rewards the world for seven days.
ColoursOfMagic = ColoursOfMagic or {}

ColoursOfMagic.config = {
	envelope = 12204,
	letter = 12205,
	-- From the wikis. ASSUMED(15.40): the chance
	envelopeMonsters = {
		"Azure Frog",
		"Badger",
		"Bat",
		"Blue Djinn",
		"Bonelord",
		"Crystal Spider",
		"Dawn Bat",
		"Deepling Guard",
		"Deepling Scout",
		"Deepling Spellsinger",
		"Deepling Worker",
		"Dragon",
		"Dragon Hatchling",
		"Dragon Lord",
		"Elder Bonelord",
		"Frost Dragon",
		"Frost Dragon Hatchling",
		"Frost Giant",
		"Frost Giantess",
		"Frost Troll",
		"Ice Witch",
		"Island Troll",
		"Lizard Chosen",
		"Lizard High Guard",
		"Lizard Legionnaire",
		"Orchid Frog",
		"Penguin",
		"Polar Bear",
		"Quara Constrictor",
		"Quara Mantassin",
		"Quara Mantassin Scout",
		"Sandcrawler",
		"Squirrel",
		"Terror Bird",
		"The Bloodweb",
		"Thornback Tortoise",
		"Tortoise",
		"Winter Wolf",
		"Yeti",
	},
	envelopeChance = 5000, -- in 100000
	-- "full" is used on oneself and becomes "rest", which is used on another player
	powders = {
		red = { full = 12226, rest = 12206 },
		yellow = { full = 12227, rest = 12207 },
		blue = { full = 12228, rest = 12208 },
	},
	wizards = {
		green = { name = "Fern of Nature", mix = { "blue", "yellow" } },
		orange = { name = "Furb of Fun", mix = { "red", "yellow" } },
		violet = { name = "Feiz of Power", mix = { "red", "blue" } },
	},
	points = { powder = 10, join = 10, exchange = 1, exchangePowders = 5, exchangeLimit = 10 },
	prices = { luck = 5, select = 20, queen = 60 },
	chessBox = 18339,
	-- weight: from 786 trials written down in the wiki
	pieces = {
		{ name = "queen", jade = 18327, obsidian = 18333, jadeWeight = 9, obsidianWeight = 7 },
		{ name = "king", jade = 18328, obsidian = 18334, jadeWeight = 31, obsidianWeight = 43 },
		{ name = "bishop", jade = 18329, obsidian = 18335, jadeWeight = 58, obsidianWeight = 41 },
		{ name = "knight", jade = 18330, obsidian = 18336, jadeWeight = 75, obsidianWeight = 69 },
		{ name = "rook", jade = 18331, obsidian = 18337, jadeWeight = 101, obsidianWeight = 105 },
		{ name = "pawn", jade = 18332, obsidian = 18338, jadeWeight = 127, obsidianWeight = 120 },
	},
	rewardTime = 7 * 24 * 60 * 60, -- seconds
	-- Feiz of Power
	potionBonus = 2,
	spellcasterExperience = 1.25,
	-- ASSUMED(15.40): only the ice witch and the draken spellweaver are named; the others are creatures that fight with spells
	spellcasters = {
		"Ice Witch",
		"Draken Spellweaver",
		"Acolyte of the Cult",
		"Adept of the Cult",
		"Blood Priest",
		"Dark Apprentice",
		"Dark Magician",
		"Elf Arcanist",
		"Enlightened of the Cult",
		"Infernalist",
		"Lizard Dragon Priest",
		"Lizard Snakecharmer",
		"Minotaur Mage",
		"Necromancer",
		"Orc Shaman",
		"Priestess",
		"Warlock",
		"Witch",
	},
	-- Fern of Nature
	potionFactor = 1.10,
	-- Furb of Fun
	partyBonus = 0.30,
	sculptFactor = 10,
	festiveItems = { 6576, 6572, 2992, 6578 }, -- fireworks rocket, party trumpet, snowball, party hat
	festiveChance = 2000, -- ASSUMED(15.40)
}

local config = ColoursOfMagic.config

local function storage()
	return kv.scoped("colours-of-magic")
end

-- Number of the current (or last) contest
function ColoursOfMagic.getContest()
	return tonumber(storage():get("contest")) or 0
end

function ColoursOfMagic.getVotes(colour)
	return tonumber(storage():get("votes-" .. colour)) or 0
end

-- The colours, from the most to the least followers
---@return table list of { colour, votes }
function ColoursOfMagic.ranking()
	local list = {}
	for _, colour in ipairs({ "green", "orange", "violet" }) do
		list[#list + 1] = { colour = colour, votes = ColoursOfMagic.getVotes(colour) }
	end
	table.sort(list, function(a, b)
		if a.votes ~= b.votes then
			return a.votes > b.votes
		end
		return a.colour < b.colour
	end)
	return list
end

-- Called while the event is on: a new contest begins when the last one was not seen for some days
function ColoursOfMagic.keepContest(now)
	local store = storage()
	if now - (tonumber(store:get("last-seen")) or 0) > 3 * 24 * 60 * 60 then
		store:set("contest", ColoursOfMagic.getContest() + 1)
		for colour in pairs(config.wizards) do
			store:set("votes-" .. colour, 0)
		end
		store:set("winner", "")
		store:set("reward-until", 0)
	end
	store:set("last-seen", now)
end

-- Called while the event is off: closes the contest once and tells which wizard rewards the world now
---@return string|nil colour
function ColoursOfMagic.closeContest(now)
	local store = storage()
	local lastSeen = tonumber(store:get("last-seen")) or 0
	if lastSeen > 0 then
		store:set("last-seen", 0)
		local first = ColoursOfMagic.ranking()[1]
		if first.votes > 0 and now - lastSeen < config.rewardTime then
			store:set("winner", first.colour)
			store:set("reward-until", now + config.rewardTime)
		end
	end
	if now < (tonumber(store:get("reward-until")) or 0) then
		return store:get("winner")
	end
	return nil
end

-- ---------------------------------------------------------------- player

local function playerStorage(player)
	return player:kv():scoped("colours-of-magic")
end

-- What this player did in this contest: { colour, wizard, exchanges }. The points stay from one contest to the next.
function ColoursOfMagic.getState(player)
	local store = playerStorage(player)
	if tonumber(store:get("contest")) ~= ColoursOfMagic.getContest() then
		return { exchanges = 0 }
	end
	return { colour = store:get("colour"), wizard = store:get("wizard"), exchanges = tonumber(store:get("exchanges")) or 0 }
end

local function setState(player, state)
	local store = playerStorage(player)
	store:set("contest", ColoursOfMagic.getContest())
	for _, key in ipairs({ "colour", "wizard", "exchanges" }) do
		if state[key] == nil then
			store:remove(key)
		else
			store:set(key, state[key])
		end
	end
end

function ColoursOfMagic.getPoints(player)
	return tonumber(playerStorage(player):get("points")) or 0
end

function ColoursOfMagic.addPoints(player, amount)
	playerStorage(player):set("points", ColoursOfMagic.getPoints(player) + amount)
end

function ColoursOfMagic.mix(first, second)
	for wizard, info in pairs(config.wizards) do
		if (info.mix[1] == first and info.mix[2] == second) or (info.mix[1] == second and info.mix[2] == first) then
			return wizard
		end
	end
	return nil
end

-- The player uses a full powder on himself
---@return boolean ok, string message
function ColoursOfMagic.mark(player, colour)
	local state = ColoursOfMagic.getState(player)
	if state.colour then
		return false, "You can use the magic powder on yourself only once."
	end
	state.colour = colour
	setState(player, state)
	ColoursOfMagic.addPoints(player, config.points.powder)
	return true, string.format("You are now marked with the colour %s. Use the rest of the powder on a player marked with another colour.", colour)
end

-- The player uses the rest of the powder on another one
---@return boolean ok, string message
function ColoursOfMagic.paint(player, target, colour)
	local state, other = ColoursOfMagic.getState(player), ColoursOfMagic.getState(target)
	if player:getId() == target:getId() then
		return false, "Use the rest of the powder on another player."
	elseif state.wizard then
		return false, string.format("You already joined %s.", config.wizards[state.wizard].name)
	elseif state.colour ~= colour then
		return false, "You have to use a powder of this colour on yourself first."
	elseif not other.colour then
		return false, "This player is not marked with a colour."
	elseif other.wizard then
		return false, "This player already joined a wizard."
	end
	local wizard = ColoursOfMagic.mix(colour, other.colour)
	if not wizard then
		return false, "This player is marked with the same colour as you."
	end
	state.wizard = wizard
	setState(player, state)
	storage():set("votes-" .. wizard, ColoursOfMagic.getVotes(wizard) + 1)
	ColoursOfMagic.addPoints(player, config.points.join)
	player:addAchievement("I Did My Part")
	player:addAchievementProgress("True Colours", 3)
	return true, string.format("The colours mix to %s. You have joined %s!", wizard, config.wizards[wizard].name)
end

-- Hands in the powders that favour the wizard of the player, five for a point
---@return number points
function ColoursOfMagic.exchange(player)
	local state = ColoursOfMagic.getState(player)
	local points, price = 0, config.points.exchangePowders
	if not state.wizard then
		return 0
	end
	local mix = config.wizards[state.wizard].mix
	local first, second = config.powders[mix[1]].full, config.powders[mix[2]].full
	while state.exchanges < config.points.exchangeLimit and player:getItemCount(first) + player:getItemCount(second) >= price do
		local take = math.min(price, player:getItemCount(first))
		if (take > 0 and not player:removeItem(first, take)) or (take < price and not player:removeItem(second, price - take)) then
			break
		end
		state.exchanges = state.exchanges + 1
		points = points + config.points.exchange
	end
	if points > 0 then
		setState(player, state)
		ColoursOfMagic.addPoints(player, points)
	end
	return points
end

-- One of the twelve figurines, with the chances of the wiki
---@return table piece, string colour
function ColoursOfMagic.drawPiece()
	local total = 0
	for _, info in ipairs(config.pieces) do
		total = total + info.jadeWeight + info.obsidianWeight
	end
	local draw = math.random(total)
	for _, info in ipairs(config.pieces) do
		for _, colour in ipairs({ "jade", "obsidian" }) do
			draw = draw - info[colour .. "Weight"]
			if draw <= 0 then
				return info, colour
			end
		end
	end
end

-- Buys a piece: kind "luck", "select" (choice: name of the piece) or "queen" (choice: colour)
---@return string|nil name of the piece, string|nil reason
function ColoursOfMagic.buyPiece(player, kind, choice)
	local price = config.prices[kind]
	if ColoursOfMagic.getPoints(player) < price then
		return nil, "points"
	end
	local piece, colour
	if kind == "luck" then
		piece, colour = ColoursOfMagic.drawPiece()
	elseif kind == "queen" then
		piece, colour = config.pieces[1], choice
	else
		colour = math.random(2) == 1 and "jade" or "obsidian"
		for index = 2, #config.pieces do
			if config.pieces[index].name == choice then
				piece = config.pieces[index]
			end
		end
	end
	if not piece or not piece[colour] then
		return nil, "choice"
	end
	if not player:addItem(piece[colour], 1, false) then
		return nil, "room"
	end
	ColoursOfMagic.addPoints(player, -price)
	return colour .. " " .. piece.name
end

-- One free box for each character
function ColoursOfMagic.giveBox(player)
	local store = playerStorage(player)
	if store:get("box") or not player:addItem(config.chessBox, 1, false) then
		return false
	end
	store:set("box", true)
	return true
end

-- ---------------------------------------------------------------- reward of the world

-- The wizard that rewards the world now (set at the start of the server)
---@return boolean
function ColoursOfMagic.isWinner(colour)
	return ColoursOfMagic.winner == colour
end

local spellcasters
function ColoursOfMagic.getExperienceFactor(monsterName)
	if ColoursOfMagic.winner ~= "violet" then
		return 1
	end
	if not spellcasters then
		spellcasters = {}
		for _, name in ipairs(config.spellcasters) do
			spellcasters[name:lower()] = true
		end
	end
	return spellcasters[monsterName:lower()] and config.spellcasterExperience or 1
end

-- ---------------------------------------------------------------- the three fans

-- Topics of the fan of a wizard. The topics are the ones of the transcript of Nathaniel; ASSUMED(15.40): the wording, and that the
-- other two answer in the same way.
---@param fan table { colour, name, element, others }
function ColoursOfMagic.setupFan(npcType, npcConfig, fan)
	local keywordHandler = KeywordHandler:new()
	local npcHandler = NpcHandler:new(keywordHandler)
	local wizard = config.wizards[fan.colour]
	local talk = {}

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

	local function handOver(piece, reason)
		if piece then
			return string.format("Here is your figurine: the %s!", piece)
		end
		return reason == "points" and "You do not have enough bonus points." or "You cannot carry the figurine."
	end

	-- the topics about the points; the player has to follow the wizard of this fan
	local function rewardAnswer(player, message)
		if ColoursOfMagic.getState(player).wizard ~= fan.colour then
			return string.format("You are not of %s colour. Either you have not joined a wizard yet or you chose a different colour. You can claim rewards here once you joined %s.", fan.colour, fan.colour)
		end
		local points = ColoursOfMagic.getPoints(player)
		if MsgContains(message, "exchange") then
			local gained = ColoursOfMagic.exchange(player)
			if gained > 0 then
				return string.format("Thank you! That makes %d bonus points for you. You have %d now.", gained, points + gained)
			end
			return string.format("Bring me %d %s or %s powders for a bonus point. I take them %d times in each contest.", config.points.exchangePowders, wizard.mix[1], wizard.mix[2], config.points.exchangeLimit)
		elseif MsgContains(message, "luck") then
			return handOver(ColoursOfMagic.buyPiece(player, "luck"))
		elseif MsgContains(message, "select") then
			talk[player:getId()] = "select"
			return string.format("For %d bonus points you can choose a {king}, {bishop}, {knight}, {rook} or {pawn}. Which one do you want?", config.prices.select)
		elseif MsgContains(message, "queen") then
			talk[player:getId()] = "queen"
			return string.format("A queen costs %d bonus points. Do you want the {jade} or the {obsidian} one?", config.prices.queen)
		elseif MsgContains(message, "chess") then
			if ColoursOfMagic.giveBox(player) then
				return "Here is your Zaoan chess box. It has room for all 32 pieces."
			end
			return "You already have your chess box, or you cannot carry it now."
		end
		return string.format("You have %d bonus points. Try your {luck} for %d points, {select} a figurine for %d or take a {queen} for %d. You can also {exchange} powders and ask for your {chess} box.", points, config.prices.luck, config.prices.select, config.prices.queen)
	end

	npcHandler:setCallback(CALLBACK_MESSAGE_DEFAULT, function(npc, creature, type, message)
		local player = Player(creature)
		if not player or not npcHandler:checkInteraction(npc, creature) then
			return false
		end
		local asked = talk[player:getId()]
		talk[player:getId()] = nil
		for _, choice in ipairs(asked == "queen" and { "jade", "obsidian" } or asked == "select" and { "king", "bishop", "knight", "rook", "pawn" } or {}) do
			if MsgContains(message, choice) then
				npcHandler:say(handOver(ColoursOfMagic.buyPiece(player, asked, choice)), npc, creature)
				return true
			end
		end
		if MsgContains(message, "status") then
			local ranking = ColoursOfMagic.ranking()
			npcHandler:say(string.format("Currently %s is winning and %s is the runner-up.", ranking[1].colour, ranking[2].colour), npc, creature)
			return true
		end
		for _, word in ipairs({ "exchange", "luck", "select", "queen", "chess", "spend", "bonus" }) do
			if MsgContains(message, word) then
				npcHandler:say(rewardAnswer(player, message), npc, creature)
				return true
			end
		end
		return true
	end)

	local function answer(words, text)
		for _, word in ipairs(words) do
			keywordHandler:addKeyword({ word }, StdModule.say, { npcHandler = npcHandler, text = text })
		end
	end
	answer({ "name" }, string.format("I'm %s, a friend of everything %s.", fan.name, fan.colour))
	answer({ "job", "fan" }, string.format("I'm a fan of %s and promote the best colour of all: %s. %s", wizard.name, fan.colour, fan.others))
	answer({ "envelope" }, "The three wizards dropped envelopes all over the world. Many creatures carry them now.")
	answer({ "powder", "join" }, "Use a powder from an envelope on yourself and the rest of it on someone who has a different colour and did not join a wizard yet. Yellow and red make orange, yellow and blue make green, red and blue make violet.")
	answer({ "wizard", "contest", "news" }, "Three wizards compete for followers: Furb of Fun is orange, Fern of Nature is green and Feiz of Power is violet. I can tell you the {status} of the contest.")
	answer({ "points", "explain" }, "Marking yourself with a colour gives 10 bonus points, joining a wizard gives 10 more, and for powders you hand in you get up to another 10. Ask me how to {spend} them.")
	answer({ "rewards" }, "I have Zaoan chess figurines: a surprise for 5 points, a figurine of your choice for 20 and a queen for 60. The {chess} box is free if you joined us.")
	answer({ fan.colour, fan.element, wizard.name:match("^(%a+)"):lower() }, string.format("%s is the wizard of %s, and %s is the colour to choose.", wizard.name, fan.element, fan.colour))

	npcHandler:setMessage(MESSAGE_GREET, "Greetings, |PLAYERNAME|. I bring {news} about the {contest} of the three wizards. We can also talk about your {bonus} first.")
	npcHandler:setMessage(MESSAGE_FAREWELL, "Farewell friend.")
	npcHandler:setMessage(MESSAGE_WALKAWAY, "Farewell friend.")
	npcHandler:addModule(FocusModule:new(), npcConfig.name, true, true, true)
end
