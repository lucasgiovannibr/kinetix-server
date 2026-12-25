-- From the wiki: out of protection zones it turns a person into a rat, a green frog or a chicken for a few seconds. It may break, and
-- in 3 of 4 times a mad sheep comes out of it, but only once in 12 hours for each character.
-- ASSUMED(15.40): the chance to break and how long the shape lasts.
Spellwand = {
	shapes = { "Rat", "Green Frog", "Chicken" },
	time = 10 * 1000, -- milliseconds
	breakChance = 10, -- percent
	sheepChance = 75, -- percent
	sheepCooldown = 12 * 60 * 60, -- seconds
}

local condition = {}
for index, shape in ipairs(Spellwand.shapes) do
	condition[index] = Condition(CONDITION_OUTFIT)
	condition[index]:setParameter(CONDITION_PARAM_TICKS, Spellwand.time)
end

-- The wand broke
---@return boolean a mad sheep came out
function Spellwand.releaseSheep(player, position, now)
	local store = player:kv():scoped("spellwand")
	if now < (tonumber(store:get("next-sheep")) or 0) or math.random(100) > Spellwand.sheepChance then
		return false
	end
	if not Game.createMonster("Mad Sheep", position) then
		return false
	end
	store:set("next-sheep", now + Spellwand.sheepCooldown)
	return true
end

local spellwand = Action()
function spellwand.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not target or not target:isCreature() then
		return false
	end
	if Tile(player:getPosition()):hasFlag(TILESTATE_PROTECTIONZONE) or Tile(toPosition):hasFlag(TILESTATE_PROTECTIONZONE) then
		player:sendCancelMessage(RETURNVALUE_ACTIONNOTPERMITTEDINPROTECTIONZONE)
		return true
	end
	if target:isPlayer() then
		local index = math.random(#Spellwand.shapes)
		condition[index]:setOutfit(MonsterType(Spellwand.shapes[index]):outfit())
		target:addCondition(condition[index])
	end
	toPosition:sendMagicEffect(CONST_ME_MAGIC_BLUE)
	if math.random(100) <= Spellwand.breakChance then
		item:remove(1)
		player:getPosition():sendMagicEffect(CONST_ME_POFF)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Your spellwand broke.")
		Spellwand.releaseSheep(player, player:getPosition(), os.time())
	end
	return true
end
spellwand:id(651)
spellwand:register()
