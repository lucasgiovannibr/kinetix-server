-- Discovery of the Cyclopedia Map: the values are kept by data/libs/systems/cyclopedia_map.lua
local quest = {
	name = "Measuring Tibia",
	startStorageId = Storage.Quest.U11_80.MeasuringTibia.Questline,
	startStorageValue = 1,
	missions = {
		[1] = {
			name = "A Speck of Land",
			storageId = Storage.Quest.U11_80.MeasuringTibia.ASpeckOfLand,
			missionId = 10520,
			startValue = 0,
			endValue = 100000, -- every area discovered
			description = function(player)
				return CyclopediaMap.getSpeckOfLandText(player)
			end,
		},
		[2] = {
			name = "The Wide World",
			storageId = Storage.Quest.U11_80.MeasuringTibia.TheWideWorld,
			missionId = 10521,
			startValue = 0,
			endValue = 20,
			description = function(player)
				return string.format("You have completely discovered %d of %d areas of Tibia.", math.max(player:getStorageValue(Storage.Quest.U11_80.MeasuringTibia.TheWideWorld), 0), CyclopediaMap.areaCount())
			end,
		},
	},
}

return quest
