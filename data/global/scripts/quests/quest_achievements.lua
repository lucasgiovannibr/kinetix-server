-- Achievements earned by finishing a quest, or one of its missions (rules of TibiaWiki, read in December 2026).
-- The checks are in AchievementRules (data/libs/systems/achievement_rules.lua).
local Quest = Storage.Quest

-- id: achievement
-- storages: { key, value } pairs, all of them with at least that value
-- kill: creature that must also be killed once
-- free: the free quests of config.lua (toggleFreeQuest) can fill the storages by themselves, so the login never
--       grants it: the player has to finish something of it
AchievementRules.setQuests({
	{ id = 16, storages = { { Quest.U7_8.FriendsAndTraders.TheMermaidMarina, 2 } }, free = true }, -- Beach Tamer
	{ id = 34, storages = { { Quest.U7_6.ExplorerSociety.TheSpectralDress, 50 } } }, -- Explorer
	{ -- Just in Time: The Ice Delivery and the Wednesday mission of Rashid
		id = 44,
		storages = { { Quest.U7_6.ExplorerSociety.TheIceDelivery, 8 }, { Quest.U8_1.TheTravellingTrader.Mission03, 3 } },
	},
	{ id = 50, storages = { { Quest.U8_2.VampireHunterQuest.Rank, 6 } } }, -- Razing!
	{ id = 51, storages = { { Quest.U8_2.TheThievesGuildQuest.Mission08, 3 } } }, -- Master Thief
	{ id = 52, storages = { { Quest.U8_2.TheThievesGuildQuest.Mission04, 8 } }, free = true }, -- Amateur Actor
	{ id = 56, storages = { { Quest.U8_2.TheDemonOak.Done, 1 } } }, -- Herbicide
	{ id = 61, storages = { { Quest.U7_9.ThePitsOfInferno.RewardChestStaffAvengerArbalest, 1 } } }, -- Ruthless
	{ id = 142, storages = { { Quest.U8_6.WrathOfTheEmperor.Mission11, 2 } } }, -- Godslayer
	{ id = 174, storages = { { Quest.U8_7.SpiritHunters.Mission01, 6 } } }, -- Afraid of no Ghost!
	{ -- Gnomish Art of War: permanent access to the three warzones
		id = 322,
		storages = {
			{ Quest.U9_60.BigfootsBurden.Warzone1Access, 1 },
			{ Quest.U9_60.BigfootsBurden.Warzone2Access, 1 },
			{ Quest.U9_60.BigfootsBurden.Warzone3Access, 1 },
		},
		free = true,
	},
	{ id = 405, storages = { { Quest.U10_80.TheLostBrotherQuest, 3 } }, kill = "the flaming orchid" }, -- Lost Palace Raider
	{ id = 489, storages = { { Quest.U12_20.KilmareshQuest.Fifth.Memories, 6 } } }, -- Sun and Sea
	{ id = 559, storages = { { Quest.U14_15.TheWayOfTheMonk.ShrinesCount, 11 } } }, -- Hope of the Merudri
})

-- Culinary Master: every dish of the Hot Cuisine Quest cooked twice. Each dish has the storage of its last cooking.
local dishes = {}
for dish = 2, 15 do
	dishes[#dishes + 1] = Quest.U8_5.HotCuisineQuest["LastInteractionDate" .. dish]
end
AchievementRules.setRepeated(5, dishes, 2)

-- Champion of Summer and Champion of Winter: 20 bosses of the Dream Scar for the chosen court
local dreamScar = {
	"plagueroot",
	"malofur mangrinder",
	"maxxenius",
	"alptramun",
	"izcandar the banished",
	"izcandar champion of winter",
	"izcandar champion of summer",
}
AchievementRules.sideKills = {
	{ id = 483, kills = 20, creatures = dreamScar, storage = Quest.U12_00.TheDreamCourts.Main.TheSummerCourt },
	{ id = 484, kills = 20, creatures = dreamScar, storage = Quest.U12_00.TheDreamCourts.Main.TheWinterCourt },
}

-- In Service of Yalahar, when the ninth mission ends. A side that never got a mission keeps its storage unset.
function AchievementRules.onYalaharDecision(player)
	local yalahar = Quest.U8_4.InServiceOfYalahar
	local withPalimuth = player:getStorageValue(yalahar.SideDecision) == 1
	local otherSide = player:getStorageValue(withPalimuth and yalahar.BadSide or yalahar.GoodSide)
	if otherSide >= 0 then
		AchievementRules.grant(player, 88) -- Turncoat
	else
		AchievementRules.grant(player, withPalimuth and 18 or 17) -- Follower of Palimuth, Follower of Azerus
	end
end
