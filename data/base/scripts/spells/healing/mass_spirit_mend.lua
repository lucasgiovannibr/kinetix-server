-- Base power 800. It does not spend Harmony (Vocation Adjustments Update 2026) and the caster only gets a lesser effect,
-- similar to Spirit Mend.
local SPELL_BASE_POWER = 800

local bosses = { "leiden", "ravennous hunger", "dorokoll the mystic", "eshtaba the conjurer", "eliz the unyielding", "mezlon the defiler", "malkhar deathbringer", "containment crystal" }

function onTargetCreature(creature, target)
	local player = creature:getPlayer()
	if not player then
		return true
	end

	local master = target:getMaster()
	if target:isMonster() and not master or master and master:isMonster() then
		if not table.contains(bosses, target:getName():lower()) then
			return true
		end
	end

	local level = player:calculateFlatDamageHealing()
	local magicLevel = player:getMagicLevel()
	local min, max
	if target:getId() == creature:getId() then
		min = level + magicLevel * 7.22 + 44
		max = level + magicLevel * 12.79 + 79
	else
		-- the same model of the other spells: an average of base power / 26 for each magic level
		local average = level + magicLevel * (SPELL_BASE_POWER / 26)
		min = average * 0.9
		max = average * 1.1
	end

	doTargetCombatHealth(creature, target, COMBAT_HEALING, min, max, CONST_ME_NONE, ORIGIN_SPELL, "Mass Spirit Mend")
	return true
end

local combat = Combat()
combat:setCallback(CALLBACK_PARAM_TARGETCREATURE, "onTargetCreature")
combat:setParameter(COMBAT_PARAM_EFFECT, CONST_ME_MAGIC_BLUE)
combat:setParameter(COMBAT_PARAM_AGGRESSIVE, 0)
combat:setParameter(COMBAT_PARAM_DISPEL, CONDITION_PARALYZE)
combat:setArea(createCombatArea(AREA_MASS_SPIRIT_MEND))

local spell = Spell("instant")

function spell.onCastSpell(creature, var)
	return combat:execute(creature, var)
end

spell:name("Mass Spirit Mend")
spell:words("exura mas nia")
spell:group("healing")
spell:vocation("monk;true", "exalted monk;true")
spell:id(296)
spell:cooldown(12 * 1000)
spell:groupCooldown(1 * 1000)
spell:level(150)
spell:mana(400)
spell:isPremium(true)
spell:isAggressive(false)

spell:castSound(SOUND_EFFECT_TYPE_SPELL_MASS_HEALING)
spell:register()
