local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	return creature:conjureItem(0, 3448, 7, CONST_ME_MAGIC_BLUE)
end

spell:name("Conjure Poisoned Arrow")
spell:words("exevo con pox")
spell:group("support")
spell:vocation("paladin;true", "royal paladin;true")
spell:id(48)
spell:cooldown(2 * 1000)
spell:groupCooldown(2 * 1000)
spell:level(16)
spell:mana(130)
spell:soul(2)
spell:isSelfTarget(true)
spell:isAggressive(false)

-- Not registered: this spell is not in spells.json of 15.40 (client.exe), so it is
-- not sent in 0xA4 nor learnable. Restore the line below to enable it again.
-- spell:register()
