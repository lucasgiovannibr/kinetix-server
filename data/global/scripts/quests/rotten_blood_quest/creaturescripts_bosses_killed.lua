local bossesRottenBlood = CreatureEvent("RottenBloodBossDeath")

function bossesRottenBlood.onDeath(creature)
	RottenBlood.winChildFight(creature:getName():lower(), creature:getDamageMap())
	return true
end

bossesRottenBlood:register()

-------------- Bakragore OnDeath --------------

-- Also on login, for who was not online anymore when Bakragore died
function Player:giveDecayingDefenderOutfit()
	if not self:kv():scoped("rotten-blood-quest"):get("bakragore") then
		return
	end
	if not self:hasOutfit("1663") or not self:hasOutfit("1662") then
		self:addOutfitAddon("1663", 1)
		self:addOutfitAddon("1662", 1)
		self:sendTextMessage(MESSAGE_EVENT_ADVANCE, "Congratulations! You have won a Decaying Defender Outfit.")
	end
end

local bakragoreOnDeath = CreatureEvent("RottenBloodBakragoreDeath")

function bakragoreOnDeath.onDeath(creature)
	RottenBlood.winBakragoreFight(creature:getDamageMap())
	onDeathForDamagingPlayers(creature, function(_, player)
		player:giveDecayingDefenderOutfit()
	end)
	return true
end

bakragoreOnDeath:register()
