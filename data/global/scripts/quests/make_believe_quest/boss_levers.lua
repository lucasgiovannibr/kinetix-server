-- Make Believe Quest (Summer Update 2026): the levers of Mimar Haffar, Maior Domus and Phosphorus, with the Boss Difficulty System.
-- The rooms are in world/custom/make-believe.otbm. From the wikis: five places, 20 h (68 h for Phosphorus) to fight again, 15 min
-- (20 min for Phosphorus) to win. ASSUMED(15.30): one player is enough, no level asked, size of the rooms and places in them.
-- The phases of the fights are in mimar_haffar_fight.lua, maior_domus_fight.lua and phosphorus_fight.lua.
local HOUR, MINUTE = 60 * 60, 60

local function places(first, step, teleport)
	local list = {}
	for i = 0, 4 do
		list[#list + 1] = { pos = Position(first.x + step.x * i, first.y + step.y * i, first.z), teleport = teleport, effect = CONST_ME_TELEPORT }
	end
	return list
end

local bosses = {
	{
		name = "Mimar Haffar",
		position = Position(34400, 32338, 10),
		lever = Position(34331, 32360, 10),
		players = places(Position(34330, 32360, 10), { x = -1, y = 0 }, Position(34400, 32347, 10)),
		-- both floors
		from = Position(34384, 32326, 9),
		to = Position(34466, 32354, 10),
		exit = Position(34328, 32363, 10),
		again = 20 * HOUR,
		limit = 15 * MINUTE,
		onStart = function(...)
			MimarHaffarFight.start(...)
		end,
	},
	{
		name = "Maior Domus",
		position = Position(34400, 32390, 4),
		lever = Position(34328, 32387, 4),
		players = places(Position(34328, 32388, 4), { x = 0, y = 1 }, Position(34400, 32396, 4)),
		from = Position(34384, 32376, 4),
		to = Position(34416, 32404, 4),
		exit = Position(34330, 32393, 4),
		again = 20 * HOUR,
		limit = 15 * MINUTE,
		onStart = function(...)
			MaiorDomusFight.start(...)
		end,
	},
	{
		name = "Phosphorus",
		position = Position(34400, 32440, 4),
		lever = Position(34328, 32417, 4),
		players = places(Position(34328, 32418, 4), { x = 0, y = 1 }, Position(34400, 32447, 4)),
		-- the three rooms
		from = Position(34386, 32427, 4),
		to = Position(34494, 32453, 4),
		exit = Position(34330, 32423, 4),
		again = 68 * HOUR,
		limit = 20 * MINUTE,
		onStart = function(...)
			PhosphorusFight.start(...)
		end,
	},
}

for _, boss in ipairs(bosses) do
	local lever = BossLever({
		boss = { name = boss.name, position = boss.position },
		timeToFightAgain = boss.again,
		timeToDefeat = boss.limit,
		playerPositions = boss.players,
		specPos = { from = boss.from, to = boss.to },
		exit = boss.exit,
		difficulty = true,
		onStart = boss.onStart,
	})
	lever:position(boss.lever)
	lever:register()
end
