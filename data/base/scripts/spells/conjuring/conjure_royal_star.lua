local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	return creature:conjureItem(0, 25759, 30, CONST_ME_MAGIC_BLUE)
end

spell:group("support")
spell:id(191)
spell:name("Conjure Royal Star")
spell:words("exevo gran con grav")
spell:cooldown(2 * 1000)
spell:groupCooldown(2 * 1000)
spell:level(150)
spell:mana(1000)
spell:soul(0)
spell:isPremium(true)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:vocation("paladin;true", "royal paladin;true")

-- Not registered: this spell is not in spells.json of 15.40 (client.exe), so it is
-- not sent in 0xA4 nor learnable. Restore the line below to enable it again.
-- spell:register()
