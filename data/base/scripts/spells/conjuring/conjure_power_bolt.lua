local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	return creature:conjureItem(0, 3450, 10, CONST_ME_MAGIC_BLUE)
end

spell:name("Conjure Power Bolt")
spell:words("exevo con vis")
spell:group("support")
spell:vocation("royal paladin;true")
spell:id(95)
spell:cooldown(2 * 1000)
spell:groupCooldown(2 * 1000)
spell:level(59)
spell:mana(700)
spell:soul(4)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)

-- Not registered: this spell is not in spells.json of 15.40 (client.exe), so it is
-- not sent in 0xA4 nor learnable. Restore the line below to enable it again.
-- spell:register()
