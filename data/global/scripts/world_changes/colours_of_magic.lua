-- The Colours of Magic: start and end of the contest, envelopes, powders and the festive reward. The rules are in
-- lib/others/colours_of_magic.lua. ColoursOfMagicActive comes from the script of the event (data/json/eventscheduler/scripts).
local config = ColoursOfMagic.config

local fans = {
	["Nathaniel"] = Position(32954, 32054, 6), -- Venore, near the boat
	["Friedolin"] = Position(32339, 31790, 7), -- Carlin, near the depot
	["Paulette"] = Position(32399, 32215, 7), -- Thais, near the knights guild
}

local function addLoot(items, chance)
	for _, name in ipairs(config.envelopeMonsters) do
		local monsterType = MonsterType(name)
		if monsterType then
			local loot = {}
			for index, item in ipairs(items) do
				loot[index] = { id = item, chance = chance }
			end
			monsterType:createLoot(loot)
		end
	end
end

function ColoursOfMagic.start()
	ColoursOfMagic.keepContest(os.time())
	ColoursOfMagic.winner = nil
	addLoot({ config.envelope }, config.envelopeChance)
	for name, position in pairs(fans) do
		local npc = Game.createNpc(name, position)
		if npc then
			npc:setMasterPos(npc:getPosition())
		else
			logger.warn("[ColoursOfMagic] could not create {} at {}", name, position)
		end
	end
end

function ColoursOfMagic.finish()
	ColoursOfMagic.winner = ColoursOfMagic.closeContest(os.time())
	if ColoursOfMagic.winner then
		logger.info("[ColoursOfMagic] the world has the reward of {}", config.wizards[ColoursOfMagic.winner].name)
	end
	if ColoursOfMagic.isWinner("orange") then
		addLoot(config.festiveItems, config.festiveChance)
	end
end

local startup = GlobalEvent("ColoursOfMagicStartup")
function startup.onStartup()
	if ColoursOfMagicActive then
		ColoursOfMagic.start()
	else
		ColoursOfMagic.finish()
	end
	return true
end
startup:register()

local alive = GlobalEvent("ColoursOfMagicAlive")
function alive.onThink()
	if ColoursOfMagicActive then
		ColoursOfMagic.keepContest(os.time())
	end
	return true
end
alive:interval(60 * 60 * 1000)
alive:register()

local envelope = Action()
function envelope.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	local colours = { "red", "yellow", "blue" }
	local powder = config.powders[colours[math.random(#colours)]].full
	item:remove(1)
	player:addItem(powder, 1)
	player:addItem(config.letter, 1)
	player:getPosition():sendMagicEffect(CONST_ME_GIFT_WRAPS)
	return true
end
envelope:id(config.envelope)
envelope:register()

local function answer(player, ok, message)
	player:sendTextMessage(ok and MESSAGE_EVENT_ADVANCE or MESSAGE_FAILURE, message)
end

local full, rest = Action(), Action()
local fullColours, restColours = {}, {}
for colour, powder in pairs(config.powders) do
	fullColours[powder.full] = colour
	restColours[powder.rest] = colour
end

function full.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not ColoursOfMagicActive then
		answer(player, false, "The contest of the three wizards is over.")
		return true
	end
	local colour = fullColours[item:getId()]
	local ok, message = ColoursOfMagic.mark(player, colour)
	answer(player, ok, message)
	if ok then
		item:transform(config.powders[colour].rest)
		player:getPosition():sendMagicEffect(CONST_ME_MAGIC_BLUE)
	end
	return true
end
full:id(config.powders.red.full, config.powders.yellow.full, config.powders.blue.full)
full:register()

function rest.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not target or not target:isPlayer() then
		return false
	end
	if not ColoursOfMagicActive then
		answer(player, false, "The contest of the three wizards is over.")
		return true
	end
	local ok, message = ColoursOfMagic.paint(player, target, restColours[item:getId()])
	answer(player, ok, message)
	if ok then
		item:remove(1)
		target:getPosition():sendMagicEffect(CONST_ME_GIFT_WRAPS)
		player:getPosition():sendMagicEffect(CONST_ME_MAGIC_GREEN)
	end
	return true
end
rest:id(config.powders.red.rest, config.powders.yellow.rest, config.powders.blue.rest)
rest:register()
