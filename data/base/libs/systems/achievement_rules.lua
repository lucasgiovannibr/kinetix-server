-- Achievements earned by collecting, killing or finishing quests: outfits, mounts, Bestiary, creatures and storages.
-- Rules as published by TibiaWiki (Fandom), read in December 2026. The ones earned by using an item, travelling or
-- working on the Task Board are granted in the script of each action, with player:addAchievementProgress.
AchievementRules = AchievementRules or {}

-- [achievement id] = look types that count with the given addons (3 = both)
AchievementRules.outfits = {
	[146] = { addons = 3, looks = { 152, 156 } }, -- Swift Death: Assassin
	[148] = { addons = 3, looks = { 153, 157 } }, -- Life on the Streets: Beggar
	[151] = { addons = 3, looks = { 128, 136 } }, -- Exemplary Citizen: Citizen
	[153] = { addons = 3, looks = { 144, 148 } }, -- Of Wolves and Bears: Druid
	[154] = { addons = 3, looks = { 129, 137 } }, -- Hunting with Style: Hunter
	[156] = { addons = 3, looks = { 131, 139 } }, -- In Shining Armor: Knight
	[157] = { addons = 3, looks = { 132, 140 } }, -- Aristocrat: Nobleman and Noblewoman
	[158] = { addons = 3, looks = { 251, 252 } }, -- Out in the Snowstorm: Norseman and Norsewoman
	[159] = { addons = 3, looks = { 146, 150 } }, -- One Thousand and One: Oriental
	[160] = { addons = 3, looks = { 151, 155 } }, -- Swashbuckler: Pirate
	[162] = { addons = 3, looks = { 133, 138 } }, -- Ritualist: male Summoner or female Mage
	[163] = { addons = 3, looks = { 335, 336 } }, -- Master of War: Warmaster
	[165] = { addons = 3, looks = { 366, 367 } }, -- Peazzekeeper: Wayfarer
	[169] = { addons = 3, looks = { 130, 141 } }, -- Alumni: male Mage or female Summoner
	[219] = { addons = 3, looks = { 432, 433 } }, -- Mystic Fabric Magic: Elementalist
	[282] = { addons = 3, looks = { 463, 464 } }, -- Spolium Profundis: Deepling
	[283] = { addons = 2, looks = { 465, 466 } }, -- Bane of the Hive: second Insectoid addon
	[324] = { addons = 3, looks = { 541, 542 } }, -- True Dedication: Demon
	[331] = { addons = 3, looks = { 574, 575 } }, -- Cave Completionist: Cave Explorer
	[406] = { addons = 3, looks = { 745, 746 } }, -- The More the Merrier: Recruiter
	[419] = { addons = 3, looks = { 929, 931 } }, -- Reason to Celebrate: Festive
	[473] = { addons = 3, looks = { 1069, 1070 } }, -- Exalted Battle Mage: Battle Mage
	[481] = { addons = 3, looks = { 1161, 1162 } }, -- Raider in the Dark: Percht Raider
	[496] = { addons = 3, looks = { 1251, 1252 } }, -- Traditionalist: Orcsoberfest Garb
	[526] = { addons = 3, looks = { 1436, 1437 } }, -- King's Council: Royal Bounacean Advisor
	[532] = { addons = 3, looks = { 1460, 1461 } }, -- Sharp Dressed: Formal Dress
	[541] = { addons = 3, looks = { 1597, 1598 } }, -- Warrior of the Iks: Ancient Aucar
	[544] = { addons = 3, looks = { 1662, 1663 } }, -- Fully Decayed: Decaying Defender
	[549] = { addons = 3, looks = { 1722, 1723 } }, -- The Rule of Raccool: Draccoon Herald
	[482] = { addons = 0, looks = { 1146, 1147 } }, -- Dream Catcher: Dream Warrior, given when The Dream Courts ends
	[553] = { addons = 3, looks = { 1774, 1775 } }, -- The Rootwalker: Rootwalker
}

-- [achievement id] = mounts, any of them is enough
AchievementRules.mounts = {
	[377] = { 71 }, -- Fabled Construction: Glooth Glider
	[390] = { 11 }, -- Thick-Skinned: Stampor
	[403] = { 38 }, -- Icy Glare: Ursagrodon
	[471] = { 87 }, -- Running the Rift: Rift Runner
	[497] = { 156, 157, 158 }, -- Do a Barrel Roll!: Rolling Barrel of any colour
	[507] = { 163 }, -- Steppe Elegance: Antelope
	[514] = { 167 }, -- You Got Horse Power: Phantasmal Jade
	[528] = { 183 }, -- Shell We Take a Ride: Shellodon
	[529] = { 182 }, -- Phantastic!: Phant
	[536] = { 201 }, -- Beaver Away: Giant Beaver
	[543] = { 206 }, -- Strangest Thing: Mutated Abomination
	[548] = { 222 }, -- Mystic Predator: Mystic Jaguar
	[552] = { 227 }, -- I Wanna Fly Away: Pegasus
	[556] = { 232 }, -- Fiend Rider: Primal Demonosaur
}

-- creatures fully unlocked in the Bestiary, by stars (2 easy, 3 medium, 4 hard)
AchievementRules.bestiary = {
	[2] = { { 10, 430 }, { 100, 431 } }, -- Little Adventure, Little Big Adventure
	[3] = { { 10, 432 }, { 100, 433 } }, -- Contender, Serious Contender
	[4] = { { 10, 434 }, { 100, 435 } }, -- Skilled Hunter, Master Hunter
}
AchievementRules.HUNTING_PERMIT = 436 -- any creature

-- [creature] = { achievement id, kills }
AchievementRules.kills = {
	["deepling scout"] = { 211, 300 }, -- Invader of the Deep
	["deepling guard"] = { 278, 300 }, -- Guardian Downfall
	["deepling spellsinger"] = { 279, 300 }, -- Death Song
	["deepling warrior"] = { 280, 300 }, -- Depth Dwellers
	["enraged white deer"] = { 213, 400 }, -- Deer Hunt
	["desperate white deer"] = { 213, 400 },
	["askarak prince"] = { 214, 100 }, -- Askarak Nemesis
	["shaburak prince"] = { 215, 100 }, -- Shaburak Nemesis
	["groam"] = { 210, 1 }, -- Eye of the Deep
	["shardhead"] = { 232, 1 }, -- Breaking the Ice
	["bibby bloodbath"] = { 297, 1 }, -- Bibby's Bloodbath
	["sight of surrender"] = { 343, 100 }, -- Never Surrender
	["gaz'haragoth"] = { 348, 1 }, -- Prison Break
	["prince drazzak"] = { 349, 1 }, -- Noblesse Obliterated
	["tremor worm"] = { 362, 1 }, -- Rumble in the Plant
	["glooth bomb"] = { 363, 1 }, -- Robo Chop
	["the scourge of oblivion"] = { 465, 1 }, -- Library Liberator
	["megasylvan yselda"] = { 522, 1 }, -- Woodcarver
	["mitmah vanguard"] = { 547, 1 }, -- Museum Goer
	-- the official ones come from an NPC after the fight; here the fight is the last step these quests have
	["drume"] = { 512, 1 }, -- Lionheart
	["the brainstealer"] = { 530, 1 }, -- Some Like It Hot
}

-- [achievement id] = creatures that must all be killed once; accepts(player) tells if the kill counts
AchievementRules.killSets = {
	[241] = { -- Pwned a Lot of Fur
		creatures = {
			"the snapper",
			"hide",
			"deathbine",
			"the bloodtusk",
			"shardhead",
			"esmeralda",
			"fleshcrawler",
			"ribstride",
			"the bloodweb",
			"thul",
			"the old widow",
			"flameborn",
			"sulphur scuttler",
			"the many",
			"the noxious spawn",
			"gorgo",
			"stonecracker",
			"leviathan",
			"kerberos",
			"ethershreck",
		},
	},
	[308] = { creatures = { "deathstrike", "gnomevil", "abyssador" } }, -- Dungeon Cleaner: the first three warzones
	[513] = { -- Soul Mender: each one with the 5 Goshnar's Taints
		creatures = { "goshnar's malice", "goshnar's hatred", "goshnar's spite", "goshnar's cruelty", "goshnar's greed" },
		accepts = function(player)
			return type(player.getTaintLevel) == "function" and (player:getTaintLevel() or 0) >= 5
		end,
	},
}

AchievementRules.ROYALTY_OF_HAZARD = { id = 538, creature = "the primal menace", level = 11 }

-- NPCs that travel by something other than a ship: [name] = { achievement, trips }
AchievementRules.trips = {
	["brodrosch"] = { "Steampunked", 100 },
	["gurbasch"] = { "Steampunked", 100 },
	["chemar"] = { "High-Flyer", 1000 },
	["gewen"] = { "High-Flyer", 1000 },
	["iyad"] = { "High-Flyer", 1000 },
	["melian"] = { "High-Flyer", 1000 },
	["pino"] = { "High-Flyer", 1000 },
	["uzon"] = { "High-Flyer", 1000 },
}

-- Characters of the staff can wear and ride everything, so owning says nothing about them.
local function isStaff(player)
	local group = player:getGroup()
	return group ~= nil and group:getAccess()
end

function AchievementRules.grant(player, id)
	if not player:hasAchievement(id) then
		player:addAchievement(id)
	end
end

-- Marks one part of a collection (a town, a doll, a boss) and grants the achievement with the last one.
function AchievementRules.collect(player, id, part, total)
	if player:hasAchievement(id) then
		return
	end
	local parts = player:kv():scoped("achievements"):scoped("parts-" .. id)
	if parts:get(part) then
		return
	end
	parts:set(part, true)
	local count = (parts:get("count") or 0) + 1
	parts:set("count", count)
	if count >= total then
		player:addAchievement(id)
	end
end

function AchievementRules.checkOutfits(player)
	if isStaff(player) then
		return
	end
	for id, rule in pairs(AchievementRules.outfits) do
		if not player:hasAchievement(id) then
			for _, look in ipairs(rule.looks) do
				if player:hasOutfit(look, rule.addons) then
					player:addAchievement(id)
					break
				end
			end
		end
	end
end

function AchievementRules.checkMounts(player)
	if isStaff(player) then
		return
	end
	for id, mounts in pairs(AchievementRules.mounts) do
		if not player:hasAchievement(id) then
			for _, mount in ipairs(mounts) do
				if player:hasMount(mount) then
					player:addAchievement(id)
					break
				end
			end
		end
	end
end

local function isFinished(player, monsterType)
	local needed = monsterType:BestiarytoKill()
	return monsterType:raceId() > 0 and needed > 0 and player:getBestiaryKillCount(monsterType:raceId()) >= needed
end

-- Only walks through the creatures of one star level, and only while one of its achievements is missing.
function AchievementRules.checkBestiary(player, stars)
	local rules = AchievementRules.bestiary[stars]
	if not rules then
		return
	end
	local missing = false
	for _, rule in ipairs(rules) do
		missing = missing or not player:hasAchievement(rule[2])
	end
	if not missing then
		return
	end
	-- a creature can have more than one type (variants) with the same race
	local races, finished = {}, 0
	for _, monsterType in ipairs(Game.getMonstersByBestiaryStars(stars)) do
		local race = monsterType:raceId()
		if not races[race] and isFinished(player, monsterType) then
			races[race] = true
			finished = finished + 1
		end
	end
	if finished > 0 then
		AchievementRules.grant(player, AchievementRules.HUNTING_PERMIT)
	end
	for _, rule in ipairs(rules) do
		if finished >= rule[1] then
			AchievementRules.grant(player, rule[2])
		end
	end
end

-- The kill is announced before it is added to the Bestiary, so the entry is read right after it.
local function checkBestiaryKill(player, monsterType)
	local needed = monsterType:BestiarytoKill()
	local race = monsterType:raceId()
	if race == 0 or needed == 0 or player:getBestiaryKillCount(race) >= needed then
		return
	end
	local playerId, name = player:getId(), monsterType:name()
	addEvent(function()
		local current, currentType = Player(playerId), MonsterType(name)
		if current and currentType and isFinished(current, currentType) then
			AchievementRules.grant(current, AchievementRules.HUNTING_PERMIT)
			AchievementRules.checkBestiary(current, currentType:BestiaryStars())
		end
	end, 100)
end

-- Quests: the rules are set by the datapack that has the maps and the storages.
AchievementRules.quests = AchievementRules.quests or {}
AchievementRules.sideKills = AchievementRules.sideKills or {}
AchievementRules.repeated = AchievementRules.repeated or {}
local questsByStorage, questsByCreature = {}, {}

function AchievementRules.setQuests(quests)
	AchievementRules.quests = quests
	questsByStorage, questsByCreature = {}, {}
	for _, quest in ipairs(quests) do
		for _, storage in ipairs(quest.storages) do
			questsByStorage[storage[1]] = questsByStorage[storage[1]] or {}
			table.insert(questsByStorage[storage[1]], quest)
		end
		if quest.kill then
			questsByCreature[quest.kill] = quest
		end
	end
end

-- reloading only the libs keeps the rules of the datapack
AchievementRules.setQuests(AchievementRules.quests)

-- Every storage of the list has to change the given number of times.
function AchievementRules.setRepeated(id, storages, times)
	for _, key in ipairs(storages) do
		AchievementRules.repeated[key] = { id = id, times = times, total = #storages * times }
	end
end

local function questKills(player)
	return player:kv():scoped("achievements"):scoped("quest-kills")
end

function AchievementRules.checkQuest(player, quest)
	if player:hasAchievement(quest.id) then
		return
	end
	for _, storage in ipairs(quest.storages) do
		if player:getStorageValue(storage[1]) < storage[2] then
			return
		end
	end
	if quest.kill and not questKills(player):get(quest.kill) then
		return
	end
	player:addAchievement(quest.id)
end

function AchievementRules.onStorageUpdate(player, key)
	-- access given by the free quests is not a finished quest
	if QuestBannersMuted then
		return
	end
	for _, quest in ipairs(questsByStorage[key] or {}) do
		AchievementRules.checkQuest(player, quest)
	end
	local rule = AchievementRules.repeated[key]
	if rule then
		local parts = player:kv():scoped("achievements"):scoped("parts-" .. rule.id)
		for time = 1, rule.times do
			local part = key .. "-" .. time
			if not parts:get(part) then
				AchievementRules.collect(player, rule.id, part, rule.total)
				break
			end
		end
	end
end

-- Soul Crusher: one creature with the Animus Mastery in each Bestiary class that exists.
AchievementRules.SOUL_CRUSHER = 554

function AchievementRules.checkAnimusMastery(player)
	if player:hasAchievement(AchievementRules.SOUL_CRUSHER) then
		return
	end
	local mastered = {}
	for stars = 0, 5 do
		for _, monsterType in ipairs(Game.getMonstersByBestiaryStars(stars)) do
			local class = monsterType:Bestiaryrace()
			if monsterType:raceId() > 0 and class > 0 and not mastered[class] then
				mastered[class] = player:hasAnimusMastery(monsterType:name())
			end
		end
	end
	local any = false
	for _, done in pairs(mastered) do
		if not done then
			return
		end
		any = true
	end
	if any then
		player:addAchievement(AchievementRules.SOUL_CRUSHER)
	end
end

local setsByCreature = {}
for id, set in pairs(AchievementRules.killSets) do
	for _, name in ipairs(set.creatures) do
		setsByCreature[name] = setsByCreature[name] or {}
		table.insert(setsByCreature[name], id)
	end
end

function AchievementRules.onKill(player, monster)
	local monsterType = monster:getType()
	if not monsterType or monster:getMaster() then
		return
	end

	local name = monsterType:name():lower()
	local rule = AchievementRules.kills[name]
	if rule then
		player:addAchievementProgress(rule[1], rule[2])
	end

	for _, id in ipairs(setsByCreature[name] or {}) do
		local set = AchievementRules.killSets[id]
		if not set.accepts or set.accepts(player) then
			AchievementRules.collect(player, id, name, #set.creatures)
		end
	end

	local quest = questsByCreature[name]
	if quest and not player:hasAchievement(quest.id) then
		questKills(player):set(name, true)
		AchievementRules.checkQuest(player, quest)
	end

	for _, side in ipairs(AchievementRules.sideKills) do
		if table.contains(side.creatures, name) and player:getStorageValue(side.storage) >= 1 then
			player:addAchievementProgress(side.id, side.kills)
		end
	end

	local hazard = AchievementRules.ROYALTY_OF_HAZARD
	if name == hazard.creature and player:getHazardSystemPoints() >= hazard.level then
		AchievementRules.grant(player, hazard.id)
	end

	checkBestiaryKill(player, monsterType)
end

-- What the character already had before these rules existed.
function AchievementRules.onLogin(player)
	AchievementRules.checkOutfits(player)
	AchievementRules.checkMounts(player)
	for stars in pairs(AchievementRules.bestiary) do
		AchievementRules.checkBestiary(player, stars)
	end
	for _, quest in ipairs(AchievementRules.quests) do
		if not quest.free then
			AchievementRules.checkQuest(player, quest)
		end
	end
end

function AchievementRules.onTravel(player, npc)
	local rule = AchievementRules.trips[npc:getName():lower()]
	if rule then
		player:addAchievementProgress(rule[1], rule[2])
	end
end

-- Outfits and mounts come from dozens of scripts (NPCs, chests, items, Store): the check stays in the functions they
-- all call. The originals are kept once, so reloading the libs does not stack the wrappers.
AchievementRules.native = AchievementRules.native or {
	addOutfit = Player.addOutfit,
	addOutfitAddon = Player.addOutfitAddon,
	addMount = Player.addMount,
}

for name, check in pairs({ addOutfit = "checkOutfits", addOutfitAddon = "checkOutfits", addMount = "checkMounts" }) do
	Player[name] = function(player, ...)
		local result = AchievementRules.native[name](player, ...)
		if result then
			AchievementRules[check](player)
		end
		return result
	end
end
