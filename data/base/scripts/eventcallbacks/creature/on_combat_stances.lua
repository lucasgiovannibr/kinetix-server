-- Stances of the 15.25/15.40 (spells in data/scripts/spells/support). The state of each stance is in
-- _G.ActiveStances[playerId][name], toggled by the spell. The numbers of the spells are changed by the server itself
-- (PlayerStances, turned on by Player:setStance); this file has the rules of the group, the healing and the auras.
--
--   Master of Flames / Thunder / Decay (server): +4% base power / +4% critical chance / +30% critical extra damage of the
--     spells of the element, and the next spell of another element is converted after a spell of the element is cast.
--     Lord of Destruction (Revelation perk of the sorcerer, stage 1/2/3, official planner 15.40) is added to these.
--   Elemental Synthesis (server): 10% of the magic level as additional ice and earth magic level.
--   Divine Defiance (server): 6% of the distance fighting as holy and healing magic level (the 12% dodge is in the StanceDodge event).
--   Shared Conservation: +10% self healing; Heal Friend and Nature's Embrace heal a second party member for 30%.
--   Aura of Sapped Strength / Exposed Weakness: spells, runes and auto attacks apply -10% damage dealt / 8% elemental
--     pierce for the attackers (the pierce is read by the server from the condition).
_G.ActiveStances = _G.ActiveStances or {}
_G.StanceSpellContext = _G.StanceSpellContext or {}

-- Rules of the stances (wiki, Stance Spells): a player has only one stance active at a time, except the sorcerers, that
-- have one elemental and one crippling stance. The stances share the "stance" group cooldown: after one is cast, all of them
-- wait for the cooldown of that stance. The wheel and the old spells are not part of these sets.
_G.StanceGroup = _G.StanceGroup or {}
StanceGroup.sets = {
	{ vocation = VOCATION.BASE_ID.SORCERER, "Master of Decay", "Master of Flames", "Master of Thunder" }, -- elemental (sorcerer)
	{ vocation = VOCATION.BASE_ID.SORCERER, "Aura of Sapped Strength", "Aura of Exposed Weakness" }, -- crippling (sorcerer)
	{ vocation = VOCATION.BASE_ID.DRUID, "Elemental Synthesis", "Shared Conservation" }, -- druid
	{ vocation = VOCATION.BASE_ID.KNIGHT, "Blood Rage", "Protector" }, -- knight
	{ vocation = VOCATION.BASE_ID.PALADIN, "Sharpshooter", "Divine Defiance" }, -- paladin
}
-- The stances that are an attribute buff of the player: the state is the condition itself, added and removed here.
StanceGroup.conditions = {
	["Blood Rage"] = AttrSubId_BloodRageProtector,
	["Protector"] = AttrSubId_BloodRageProtector,
	["Sharpshooter"] = AttrSubId_Sharpshooter,
}
StanceGroup.lastCast = StanceGroup.lastCast or {}

-- The buff of these stances: the condition is not saved with the player, so it is added again when the player enters.
local function addBuff(player, name)
	local subId = StanceGroup.conditions[name]
	if not subId then
		return
	end
	local condition = Condition(CONDITION_ATTRIBUTES)
	condition:setParameter(CONDITION_PARAM_SUBID, subId)
	condition:setParameter(CONDITION_PARAM_TICKS, -1)
	if name == "Blood Rage" then
		condition:setParameter(CONDITION_PARAM_SKILL_MELEEPERCENT, 125)
		condition:setParameter(CONDITION_PARAM_BUFF_DAMAGERECEIVED, 115)
	elseif name == "Protector" then
		condition:setParameter(CONDITION_PARAM_SKILL_SHIELDPERCENT, 130)
		condition:setParameter(CONDITION_PARAM_BUFF_DAMAGEDEALT, 85)
		condition:setParameter(CONDITION_PARAM_BUFF_DAMAGERECEIVED, 85)
	elseif name == "Sharpshooter" then
		condition:setParameter(CONDITION_PARAM_SKILL_DISTANCEPERCENT, 132)
	end
	condition:setParameter(CONDITION_PARAM_BUFF_SPELL, true)
	player:addCondition(condition)
end

local function conditionActive(player, name)
	local subId = StanceGroup.conditions[name]
	return subId ~= nil and player:getCondition(CONDITION_ATTRIBUTES, CONDITIONID_COMBAT, subId) ~= nil
end

local function isActive(player, stances, name)
	if StanceGroup.conditions[name] then
		return conditionActive(player, name)
	end
	return stances[name] == true
end

local function deactivate(player, stances, name)
	stances[name] = nil
	player:setStance(name, false)
	local subId = StanceGroup.conditions[name]
	if subId and conditionActive(player, name) then
		player:removeCondition(CONDITION_ATTRIBUTES, CONDITIONID_COMBAT, subId)
	end
end

local function activate(player, stances, name)
	stances[name] = true
	player:setStance(name, true)
	addBuff(player, name)
end

-- The stances last between sessions: the active ones are kept in the player.
local function save(player, stances)
	local names = {}
	for name in pairs(stances) do
		names[#names + 1] = name
	end
	table.sort(names)
	player:kv():scoped("spells"):set("stances", table.concat(names, ";"))
end

-- Turns on again the stances that the player had, on login. A stance of another vocation is dropped.
function StanceGroup.restore(player)
	local stances = {}
	_G.ActiveStances[player:getId()] = stances
	local vocation = player:getVocation():getBaseId()
	for name in (player:kv():scoped("spells"):get("stances") or ""):gmatch("[^;]+") do
		for _, set in ipairs(StanceGroup.sets) do
			if set.vocation == vocation and table.contains(set, name) then
				activate(player, stances, name)
			end
		end
	end

	-- the virtue of the monk is saved by the server, but not the fist fighting of the Virtue of Justice
	if player:getVirtue() == Virtue_Justice then
		local condition = Condition(CONDITION_ATTRIBUTES)
		condition:setParameter(CONDITION_PARAM_SUBID, AttrSubId_VirtueOfJustice)
		condition:setParameter(CONDITION_PARAM_TICKS, -1)
		condition:setParameter(CONDITION_PARAM_SKILL_FISTPERCENT, 115)
		condition:setParameter(CONDITION_PARAM_BUFF_SPELL, true)
		player:addCondition(condition)
	end
end

-- Casts a stance: checks the cooldown of the group, turns the others of its set off and toggles it.
-- Returns whether it was cast and whether the stance is now active.
function StanceGroup.toggle(player, name, cooldown)
	-- The cooldown shared by the stances is the secondary group of the spells (group 11, SPELLGROUP_STANCE of the
	-- official spells.json; the auras are in the crippling group), checked and sent to the client by the server.
	local playerId = player:getId()

	local stances = _G.ActiveStances[playerId] or {}
	_G.ActiveStances[playerId] = stances
	local activating = not isActive(player, stances, name)
	if activating then
		for _, set in ipairs(StanceGroup.sets) do
			for _, member in ipairs(set) do
				if member == name then
					for _, other in ipairs(set) do
						deactivate(player, stances, other)
					end
				end
			end
		end
		activate(player, stances, name)
	else
		deactivate(player, stances, name)
	end
	save(player, stances)
	player:sendTextMessage(MESSAGE_LOOK, name .. (activating and " activated." or " deactivated."))
	return true, activating
end

local AURA_SAP_SUBID = 77001
local AURA_EXPOSE_SUBID = 77002 -- read by the server (Monster::blockHit): 8% elemental pierce
local SECONDARY_HEAL_PERCENT = 30
local SELF_HEAL_BONUS = 10

local function active(player, name)
	local stances = _G.ActiveStances[player:getId()]
	return stances ~= nil and stances[name] == true
end

local function scale(damage, factor)
	for _, entry in ipairs({ damage.primary, damage.secondary }) do
		if entry and tonumber(entry.value) and entry.value ~= 0 then
			entry.value = math.floor(entry.value * factor)
		end
	end
end

-- Other party member with the lowest health that is not the original target of the heal.
local function secondaryHealTarget(caster, original)
	local party = caster:getParty()
	if not party then
		return nil
	end
	local members = party:getMembers()
	members[#members + 1] = party:getLeader()
	local best, bestRatio
	for _, member in ipairs(members) do
		if member ~= caster and member ~= original and member:getPosition():getDistance(caster:getPosition()) <= 7 then
			local ratio = member:getHealth() / math.max(1, member:getMaxHealth())
			if not bestRatio or ratio < bestRatio then
				best, bestRatio = member, ratio
			end
		end
	end
	return best
end

local function applyAuras(caster, target)
	if not target:isMonster() or target:getMaster() then
		return
	end
	if active(caster, "Aura of Sapped Strength") then
		local condition = Condition(CONDITION_ATTRIBUTES)
		condition:setParameter(CONDITION_PARAM_SUBID, AURA_SAP_SUBID)
		condition:setParameter(CONDITION_PARAM_TICKS, 16000)
		condition:setParameter(CONDITION_PARAM_BUFF_DAMAGEDEALT, 90)
		target:addCondition(condition)
	end
	if active(caster, "Aura of Exposed Weakness") then
		local condition = Condition(CONDITION_ATTRIBUTES)
		condition:setParameter(CONDITION_PARAM_SUBID, AURA_EXPOSE_SUBID)
		condition:setParameter(CONDITION_PARAM_TICKS, 16000)
		target:addCondition(condition)
	end
end

local callback = EventCallback("StancesCreatureOnCombat")

function callback.creatureOnCombat(caster, target, damage)
	if not caster or not target or not damage or not caster:isPlayer() then
		return
	end
	local stances = _G.ActiveStances[caster:getId()]
	if not stances then
		return
	end
	local type = damage.primary.type
	local isSpell = damage.origin == ORIGIN_SPELL

	if type == COMBAT_HEALING then
		if not isSpell then
			return
		end
		local factor = 1
		if stances["Shared Conservation"] and caster == target then
			factor = factor + SELF_HEAL_BONUS / 100
		end
		if factor ~= 1 then
			scale(damage, factor)
		end
		-- Heal Friend and Nature's Embrace: a second party member receives 30% of the heal
		local context = _G.StanceSpellContext[caster:getId()]
		if stances["Shared Conservation"] and context and caster ~= target and target:isPlayer() then
			local secondary = secondaryHealTarget(caster, target)
			if secondary then
				secondary:addHealth(math.floor(damage.primary.value * SECONDARY_HEAL_PERCENT / 100))
				secondary:getPosition():sendMagicEffect(CONST_ME_MAGIC_BLUE)
			end
		end
		return
	end

	applyAuras(caster, target)
end

callback:register()

-- Divine Defiance: 12% dodge against enemies that are not adjacent.
local dodge = CreatureEvent("StanceDodge")

function dodge.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	if attacker and creature:isPlayer() and primaryType ~= COMBAT_HEALING and _G.ActiveStances[creature:getId()] and _G.ActiveStances[creature:getId()]["Divine Defiance"] then
		if attacker:getPosition():getDistance(creature:getPosition()) > 1 and math.random(100) <= 12 then
			creature:getPosition():sendMagicEffect(CONST_ME_POFF)
			return 0, primaryType, 0, secondaryType
		end
	end
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

dodge:register()

-- Clears the state of the player that logs out; the active stances are kept for the next login (StanceGroup.restore).
local logout = CreatureEvent("StanceLogout")

function logout.onLogout(player)
	for _, subId in pairs(StanceGroup.conditions) do
		player:removeCondition(CONDITION_ATTRIBUTES, CONDITIONID_COMBAT, subId)
	end
	_G.ActiveStances[player:getId()] = nil
	_G.StanceSpellContext[player:getId()] = nil
	StanceGroup.lastCast[player:getId()] = nil
	return true
end

logout:register()
