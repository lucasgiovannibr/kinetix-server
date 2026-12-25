-- Demon's Lullaby: from the server save of May 7 to the one of May 14. DemonsLullabyActive comes from the script of the event
-- (data/json/eventscheduler/scripts). From the fansites:
-- * the Demon Mother, in the Jakundaf Desert, gives one of her babies. Used once it tells what it wants, used on that thing within 15
--   seconds it is happy and sleeps for 20 hours. After six wishes it is pleased and goes back to the mother
-- * each character who brings one back gets a demon baby doll and the achievement Baby Sitter; after five years, Nanny from Hell
-- * with 500 babies back the world has 50% more experience for the next seven days
-- ASSUMED(15.40): the order of the wishes, how often a wish asks for more of the same and the words of the messages.
DemonsLullaby = DemonsLullaby or {}
local Event = DemonsLullaby

Event.config = {
	needed = 500, -- lower it for a world with few players
	wishes = 6,
	sleep = 20 * 60 * 60, -- seconds
	attention = 15, -- seconds
	years = 5,
	mother = Position(32640, 32112, 7),
	dolls = { 12575, 12576, 12577, 12578, 30362, 30363, 30364 },
}
Event.AWAKE, Event.WISH, Event.SLEEP, Event.PLEASED, Event.KISS = 12178, 12179, 12180, 12181, 12182

local config = Event.config

Event.quest = Event.quest or WorldQuest.new("demons-lullaby", {
	needed = config.needed,
	rewardTime = 7 * 24 * 60 * 60,
	experience = 1.5,
})
local quest = Event.quest

-- "names": what the infant has to be used on. "eat": the thing is gone after it. "times": how often it may ask for the same.
-- "place": the player has to be there. "kiss": a creature or another infant
Event.wishes = {
	{ text = "The baby wants to eat dragon ham.", names = { "dragon ham" }, eat = true, times = 3 },
	{ text = "The baby wants to eat a firefly.", names = { "firefly" } },
	{ text = "The baby wants to eat worms.", names = { "worm" }, eat = true },
	{ text = "The baby wants to eat a black sheep.", names = { "black sheep" }, eat = true },
	{ text = "The baby wants to eat mouldy cheese.", names = { "mouldy cheese" }, eat = true, times = 3 },
	{ text = "The baby has a stomach ache. Maybe you can fish out what it has eaten.", names = { "fishing rod" }, times = 3, found = { "a broken sword", "a torn book", "a worn leather boot", "a skull" } },
	{ text = "The baby wants to kiss another demon baby.", names = { "demon infant" }, kiss = true },
	{ text = "The baby wants to kiss a dragon.", names = { "dragon" }, kiss = true },
	{ text = "The baby wants to kiss a fire devil.", names = { "fire devil" }, kiss = true },
	{ text = "The baby wants to take a bath in lava.", names = { "lava" } },
	{ text = "The baby wants a pacifier. A hammer should do.", names = { "hammer" } },
	{ text = "The baby wants to see the big ship in Venore.", place = { from = Position(32940, 32012, 5), to = Position(32968, 32032, 6) }, sick = true },
	{ text = "The baby wants to see the isle of the old dragons.", place = { from = Position(32770, 31552, 0), to = Position(32829, 31620, 15) } },
	{ text = "The baby wants to see the emperor of the dwarves.", place = { from = Position(32617, 31916, 3), to = Position(32633, 31931, 3) } },
	{ text = "The baby wants to see the house of Santa Claus.", place = { from = Position(31940, 31706, 7), to = Position(31966, 31730, 7) } },
	{ text = "The baby wants to drink beer.", names = { "beer cask" } },
	{ text = "The baby wants to play a war drum.", names = { "war drum" } },
	{ text = "The baby wants to play in the sand and build castles.", names = { "sand" } },
	{ text = "The baby wants to play in a wheat field.", names = { "wheat" } },
	{ text = "The baby wants to lick some snow.", names = { "snow" } },
}

-- until when the infant of each player listens
Event.attention = Event.attention or {}

local function say(player, message)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, message)
end

function Event.done(player)
	return quest:getMark(player, "done")
end

function Event.currentWish(player)
	return Event.wishes[quest:getMark(player, "wish")]
end

local function newWish(player)
	local last, index = quest:getMark(player, "wish"), nil
	repeat
		index = math.random(#Event.wishes)
	until index ~= last
	quest:setMark(player, "wish", index)
	quest:setMark(player, "times", math.random(Event.wishes[index].times or 1))
end

---@return boolean the player has a new baby
function Event.giveBaby(player)
	if not player:addItem(Event.AWAKE, 1, false) then
		return false
	end
	quest:setMark(player, "taken", 1)
	newWish(player)
	return true
end

---@return boolean
function Event.isWish(wish, player, name, position)
	if wish.place then
		local here, from, to = player:getPosition(), wish.place.from, wish.place.to
		return here.x >= from.x and here.x <= to.x and here.y >= from.y and here.y <= to.y and here.z >= from.z and here.z <= to.z
	end
	if table.contains(wish.names, name) then
		return true
	end
	-- the ground under what was clicked counts as well
	local tile = position and position.x ~= CONTAINER_POSITION and Tile(position)
	local ground = tile and tile:getGround()
	return ground ~= nil and ground ~= false and table.contains(wish.names, ground:getName():lower())
end

local function please(player, infant)
	local done = Event.done(player) + 1
	quest:setMark(player, "done", done)
	Event.attention[player:getId()] = nil
	player:getPosition():sendMagicEffect(CONST_ME_HEARTS)
	if done >= config.wishes then
		infant:transform(Event.PLEASED)
		say(player, "The baby is pleased. Bring it back to its mother!")
		return
	end
	quest:setMark(player, "sleep", os.time() + config.sleep)
	newWish(player)
	infant:transform(Event.SLEEP)
	say(player, "The baby is happy and falls asleep.")
end

-- The first use: attention
function Event.listen(player, infant, now)
	local wish = Event.currentWish(player)
	if quest:getMark(player, "taken") == 0 or not wish then
		say(player, "This is not your baby.")
		return
	end
	infant:transform(wish.kiss and Event.KISS or Event.WISH)
	Event.attention[player:getId()] = now + config.attention
	say(player, wish.text)
	-- it cries again after some seconds
	addEvent(function(playerId, id)
		local owner = Player(playerId)
		local baby = owner and Event.attention[playerId] and os.time() >= Event.attention[playerId] and owner:getItemById(id, true)
		if baby then
			baby:transform(Event.AWAKE)
			Event.attention[playerId] = nil
			say(owner, "The baby starts to cry again.")
		end
	end, (config.attention + 1) * 1000, player:getId(), infant:getId())
end

-- The second use: on something
function Event.offer(player, infant, target, position, now)
	local wish = Event.currentWish(player)
	if not wish or quest:getMark(player, "taken") == 0 then
		say(player, "This is not your baby.")
		return
	end
	if now > (Event.attention[player:getId()] or 0) then
		infant:transform(Event.AWAKE)
		say(player, "The baby starts to cry again. Get its attention first.")
		return
	end
	local isThing = target and (target:isItem() or target:isCreature())
	local name = isThing and target:getName():lower() or ""
	if target and target:isItem() and target == infant then
		name = ""
	end
	if not Event.isWish(wish, player, name, position) then
		say(player, "The baby does not want this.")
		return
	end
	if wish.eat and table.contains(wish.names, name) then
		target:getPosition():sendMagicEffect(CONST_ME_DRAWBLOOD)
		if target:isItem() then
			target:remove(1)
		else
			target:remove()
		end
	end
	if wish.sick then
		local outfit = Condition(CONDITION_OUTFIT)
		outfit:setTicks(5 * 1000)
		outfit:setOutfit({ lookType = 299 }) -- bog raider
		player:addCondition(outfit)
	end
	local times = quest:getMark(player, "times") - 1
	if times > 0 then
		quest:setMark(player, "times", times)
		Event.attention[player:getId()] = now + config.attention
		say(player, wish.found and ("You fish out " .. wish.found[math.random(#wish.found)] .. ". There is still something.") or "The baby wants more!")
		return
	end
	please(player, infant)
end

---@return string message
function Event.returnBaby(player)
	if quest:getMark(player, "returned") > 0 then
		return "You already took care of one of my babies this year. You have my gratitude, human!"
	end
	if player:getItemCount(Event.PLEASED) == 0 then
		return "My baby is not pleased yet. Take care of it!"
	end
	if not player:addItem(config.dolls[math.random(#config.dolls)], 1, false) then
		return "I have a present for you, but you have no room for it."
	end
	player:removeItem(Event.PLEASED, 1)
	quest:setMark(player, "returned", 1)
	player:addAchievement("Baby Sitter")
	player:addAchievement("I Did My Part")
	if quest:addTotal(player, "years", 1) >= config.years then
		player:addAchievement("Nanny from Hell")
	end
	if quest:add(1) then
		WorldQuest.broadcast("The demon mother is pleased with your world!")
	end
	return "My baby is pleased! Take this doll, so you will not forget it."
end

-- ---------------------------------------------------------------- events of the server

local startup = GlobalEvent("DemonsLullabyStartup")
function startup.onStartup()
	if DemonsLullabyActive then
		quest:keepEdition(os.time())
		WorldQuest.placeNpc("Demon Mother", config.mother)
	else
		quest:updateReward(os.time())
	end
	return true
end
startup:register()

local clock = GlobalEvent("DemonsLullabyClock")
function clock.onThink()
	if DemonsLullabyActive then
		quest:keepEdition(os.time())
	end
	return true
end
clock:interval(5 * 60 * 1000)
clock:register()

local login = CreatureEvent("DemonsLullabyLogin")
function login.onLogin(player)
	if quest.reward then
		player:sendTextMessage(MESSAGE_LOGIN, "Your world has pleased the demon mother. You gain more experience!")
	elseif not DemonsLullabyActive and quest:canClaim(os.time()) then
		player:sendTextMessage(MESSAGE_LOGIN, "The demon mother is disappointed with your world.")
	end
	return true
end
login:register()

local infant = Action()
function infant.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	local id, now = item:getId(), os.time()
	if not DemonsLullabyActive then
		say(player, "The baby does not react any more.")
	elseif id == Event.SLEEP then
		if now < quest:getMark(player, "sleep") then
			say(player, "The baby is fast asleep.")
		else
			item:transform(Event.AWAKE)
			say(player, "The baby wakes up and starts to cry.")
		end
	elseif id == Event.AWAKE then
		Event.listen(player, item, now)
	elseif id == Event.PLEASED then
		say(player, "The baby is pleased. Bring it back to its mother!")
	else
		Event.offer(player, item, target, toPosition, now)
	end
	return true
end
infant:id(Event.AWAKE, Event.WISH, Event.SLEEP, Event.PLEASED, Event.KISS)
infant:allowFarUse(true)
infant:register()
