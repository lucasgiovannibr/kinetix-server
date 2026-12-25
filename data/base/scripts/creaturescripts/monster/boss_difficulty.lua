-- Boss Difficulty System: escala do dano recebido e limpeza do estado. Regras em libs/systems/boss_difficulty.lua.
-- Registrado nos jogadores da luta e nos summons deles (BossDifficulty.beginFight e BossDifficulty.watchFight).
local damage = CreatureEvent("BossDifficultyDamage")

function damage.onHealthChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	-- attacker pode ser nil (campo ou magia da sala): scaleDamage decide pela zona da luta.
	if not creature or not next(BossDifficulty.fights) then
		return primaryDamage, primaryType, secondaryDamage, secondaryType
	end
	primaryDamage = BossDifficulty.scaleDamage(creature, attacker, primaryDamage, primaryType)
	secondaryDamage = BossDifficulty.scaleDamage(creature, attacker, secondaryDamage, secondaryType)
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

damage:register()

-- Mana drain dos monstros. O dano absorvido pelo Magic Shield ja vem escalado do onHealthChange.
local mana = CreatureEvent("BossDifficultyMana")

function mana.onManaChange(creature, attacker, primaryDamage, primaryType, secondaryDamage, secondaryType, origin)
	if not creature or not next(BossDifficulty.fights) then
		return primaryDamage, primaryType, secondaryDamage, secondaryType
	end
	primaryDamage = BossDifficulty.scaleManaDamage(creature, attacker, primaryDamage, primaryType)
	secondaryDamage = BossDifficulty.scaleManaDamage(creature, attacker, secondaryDamage, secondaryType)
	return primaryDamage, primaryType, secondaryDamage, secondaryType
end

mana:register()

local logout = CreatureEvent("BossDifficultyLogout")

function logout.onLogout(player)
	BossDifficulty.dropPlayer(player:getId())
	if BossDifficulty.dropWindowPlayer then
		BossDifficulty.dropWindowPlayer(player:getId())
	end
	return true
end

logout:register()
