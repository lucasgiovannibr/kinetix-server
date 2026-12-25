-- Skill Trainer (All): the player picks the skill in the dialog of the 15.40 client (0x1B, answered by 0x74)
local ALL_SKILLS = -2

local setting = {
	[16198] = SKILL_SWORD,
	[16199] = SKILL_AXE,
	[16200] = SKILL_CLUB,
	[16201] = SKILL_DISTANCE,
	[16202] = SKILL_MAGLEVEL,
	[50296] = SKILL_FIST,
	[52963] = ALL_SKILLS, -- ASSUMED(15.40): object id
}

local skillTrainer = Action()

function skillTrainer.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	-- free accounts may train offline since 07 Oct 2024
	local skill = setting[item:getId()]
	if player:isPzLocked() then
		return false
	end

	if skill == ALL_SKILLS then
		player:sendMultiOfflineTrainingDialog(item:getPosition())
		return true
	end

	player:setOfflineTrainingSkill(skill)
	player:remove(false)
	return true
end

for index, value in pairs(setting) do
	skillTrainer:id(index)
end

skillTrainer:register()
