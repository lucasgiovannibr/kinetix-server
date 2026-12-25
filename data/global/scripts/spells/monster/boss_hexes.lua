-- Hexes cast by bosses. ASSUMED(15.40): the percentages (the wiki gives "50%?") and how long the hexes last.
local HEX_DURATION = 10 * 1000

local lesserCondition = Condition(CONDITION_LESSERHEX)
lesserCondition:setParameter(CONDITION_PARAM_BUFF_HEALINGRECEIVED, 50)
lesserCondition:setParameter(CONDITION_PARAM_TICKS, HEX_DURATION)

local lesserCombat = Combat()
lesserCombat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_STUN)
lesserCombat:addCondition(lesserCondition)

local lesserHex = Spell("instant")

function lesserHex.onCastSpell(creature, var)
	return lesserCombat:execute(creature, var)
end

lesserHex:name("boss lesser hex")
lesserHex:words("###951")
lesserHex:blockWalls(true)
lesserHex:needTarget(true)
lesserHex:needLearn(true)
lesserHex:isAggressive(true)
lesserHex:register()

local greaterCondition = Condition(CONDITION_GREATERHEX)
greaterCondition:setParameter(CONDITION_PARAM_BUFF_HEALINGRECEIVED, 50)
greaterCondition:setParameter(CONDITION_PARAM_BUFF_DAMAGEDEALT, 50)
greaterCondition:setParameter(CONDITION_PARAM_STAT_MAXHITPOINTSPERCENT, 40)
greaterCondition:setParameter(CONDITION_PARAM_TICKS, HEX_DURATION)

local beamCombat = Combat()
beamCombat:setParameter(COMBAT_PARAM_TYPE, COMBAT_DEATHDAMAGE)
beamCombat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_MORTAREA)
beamCombat:setArea(createCombatArea({ { 1 }, { 1 }, { 1 }, { 1 }, { 1 }, { 1 }, { 1 }, { 1 }, { 3 } }))
beamCombat:addCondition(greaterCondition)

local zelosBeam = Spell("instant")

function zelosBeam.onCastSpell(creature, var)
	return beamCombat:execute(creature, var)
end

zelosBeam:name("king zelos hex beam")
zelosBeam:words("###952")
zelosBeam:needLearn(true)
zelosBeam:needDirection(true)
zelosBeam:isAggressive(true)
zelosBeam:register()

-- Ichgahal applies the three levels. ASSUMED(15.40): each hit raises the level by one while the hex lasts.
local intenseCondition = Condition(CONDITION_INTENSEHEX)
intenseCondition:setParameter(CONDITION_PARAM_BUFF_HEALINGRECEIVED, 50)
intenseCondition:setParameter(CONDITION_PARAM_BUFF_DAMAGEDEALT, 50)
intenseCondition:setParameter(CONDITION_PARAM_TICKS, HEX_DURATION)

local intenseCombat = Combat()
intenseCombat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_STUN)
intenseCombat:addCondition(intenseCondition)

local greaterCombat = Combat()
greaterCombat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_STUN)
greaterCombat:addCondition(greaterCondition)

local ichgahalHex = Spell("instant")

function ichgahalHex.onCastSpell(creature, var)
	local target = creature:getTarget()
	if not target or not target:isPlayer() then
		return false
	end

	if target:hasCondition(CONDITION_GREATERHEX) then
		return greaterCombat:execute(creature, var)
	elseif target:hasCondition(CONDITION_INTENSEHEX) then
		target:removeCondition(CONDITION_INTENSEHEX)
		return greaterCombat:execute(creature, var)
	elseif target:hasCondition(CONDITION_LESSERHEX) then
		target:removeCondition(CONDITION_LESSERHEX)
		return intenseCombat:execute(creature, var)
	end
	return lesserCombat:execute(creature, var)
end

ichgahalHex:name("ichgahal hex")
ichgahalHex:words("###953")
ichgahalHex:blockWalls(true)
ichgahalHex:needTarget(true)
ichgahalHex:needLearn(true)
ichgahalHex:isAggressive(true)
ichgahalHex:register()
