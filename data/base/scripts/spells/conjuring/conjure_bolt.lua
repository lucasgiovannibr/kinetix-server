local spell = Spell("instant")

function spell.onCastSpell(creature, variant)
	return creature:conjureItem(0, 3446, 5, CONST_ME_MAGIC_BLUE)
end

spell:name("Conjure Bolt")
spell:words("exevo con mort")
spell:group("support")
spell:vocation("paladin;true", "royal paladin;true")
spell:castSound(SOUND_EFFECT_TYPE_SPELL_CONJURE_ARROW)
spell:id(79)
spell:cooldown(2 * 1000)
spell:groupCooldown(2 * 1000)
spell:level(17)
spell:mana(140)
spell:soul(2)
spell:isSelfTarget(true)
spell:isAggressive(false)
spell:isPremium(true)

-- Not registered: this spell is not in spells.json of 15.40 (client.exe), so it is
-- not sent in 0xA4 nor learnable. Restore the line below to enable it again.
-- spell:register()
