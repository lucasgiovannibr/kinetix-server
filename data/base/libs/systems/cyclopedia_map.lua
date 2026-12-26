-- Cyclopedia Map (0xDD server -> client, 0xDB client -> server).
-- Byte layouts and the sense of the fields are the official ones, read from 15.40 (client.exe): 0xDD reader
-- 0x1406693f0 and its handler 0x1402c3710, 0xDB writer 0x140687a10. Where the client does not settle a rule, the
-- value is marked ASSUMED(15.40).
--
-- The OTClient reads the same bytes in modules/game_cyclopedia/tab/map/map.lua (Cyclopedia.readMapData).
-- Exploration state lives in the player KV (scope "cyclopedia-map"); there is no table in the database.
-- The donations and the Improved Respawn Rate follow the published rules (see the section below).

if not CyclopediaMapAreas then
	dofile(CORE_DIRECTORY .. "/modules/scripts/cyclopedia_map/areas_data.lua")
end
if not CyclopediaMapGrid then
	dofile(CORE_DIRECTORY .. "/modules/scripts/cyclopedia_map/grid_data.lua")
end
if not CyclopediaMapPassages then
	dofile(CORE_DIRECTORY .. "/modules/scripts/cyclopedia_map/passages_data.lua")
end
if not CyclopediaMapPoints then
	dofile(CORE_DIRECTORY .. "/modules/scripts/cyclopedia_map/points_data.lua")
end

-- speed given now to each player, by id: kept when the scripts are reloaded, to be taken back later
local appliedSpeed = CyclopediaMap and CyclopediaMap.appliedSpeed or {}

CyclopediaMap = {
	OPCODE_DATA = 0xDD,
	OPCODE_ACTION = 0xDB,

	-- 0xDD subtypes, 15.40 (client.exe) switch cases
	DATA_MINIMAP_MARKER = 0, -- position, u8 icon, string16 (sent by the C++ ProtocolGame::sendAddMarker)
	DATA_DISCOVERY = 1,
	DATA_ACTIVE_RAID = 2,
	DATA_IMMINENT_RAID_AREA = 3,
	DATA_IMMINENT_RAID_SUBAREA = 4,
	DATA_SUBAREA = 5,
	DATA_PASSAGE = 6,
	DATA_SUBAREA_CREATURES = 7,
	DATA_CREATURE_BESTIARY = 8,
	DATA_DONATIONS = 9,
	DATA_CURRENT_AREA = 10, -- CyclopediaMapPlayerArea  ASSUMED(15.40): the subarea where the player stands
	DATA_EXPLORATION_REWARD = 11, -- CyclopediaMapExplorationRewardInfo: speed bonus of the discovered areas

	-- 0xDB first byte, CYCLOPEDIA_MAP_ACTION_* of 15.40 (client.exe)
	ACTION_RESET_POINTS = 0, -- u16 subarea: RESET_VIEWPOINTS
	ACTION_DONATE = 1, -- u16 area, u32 gold: DONATE_AREA
	ACTION_GET_PROGRESS = 2, -- u16 subarea: RETRIEVE_SUBAREA_EXPLORATION_PROGRESS, sent when a subarea is selected

	-- EXPLORE_GRADE_* (u8 after the area in subtype 1)
	GRADE_NEWBIE = 0,
	GRADE_ONE = 1, -- from 30%: NPCs
	GRADE_TWO = 2, -- from 70%: passages
	GRADE_FULLY_EXPLORED = 3, -- creatures, raid warnings and speed

	-- RAID_CHANGE_* (subtype 2) and VIEWPOINT_TYPE_* (entries of subtype 5)
	RAID_ADD = 0,
	RAID_REMOVE = 1,
	VIEWPOINT_REACHED = 1,

	-- MONSTER_OCCURRENCES_IN_VICINITY_* (subtype 7)
	OCCURRENCE_COMMON = 0,
	OCCURRENCE_RARE = 1,
	OCCURRENCE_VARYING = 2,
	-- ASSUMED(15.40): a creature is rare when it takes at least this long to come back or is alone in the subarea
	RARE_INTERVAL = 10 * 60,

	-- the client shows 7/7 for a complete subarea
	POINTS_PER_SUBAREA = 7,
	-- "more than 7 are generated for each subarea" (TibiaWiki). ASSUMED(15.40): the exact number
	POINTS_GENERATED = 10,
	-- in the pictures of TibiaWiki a point 4 squares away is not found yet and, one step later, 3 squares away, it is.
	-- ASSUMED(15.40): the same distance in every direction
	FIND_RANGE = 3,
	MESSAGE_POINT_FOUND = "Well done! You discovered a point of interest!",
	GROUND_FLOOR = 7,
	-- longest walk between two checks; anything longer is a teleport
	MAX_STEP = 15,
	-- half of the game window: new points stay out of it, and only the points inside it are shown
	VIEW_X = 8,
	VIEW_Y = 6,
	EFFECT_POINT = CONST_ME_PINK_VORTEX,
	EFFECT_POINT_FOUND = CONST_ME_PINK_BEAM,

	-- fully discovered areas for the Discoverer outfit and its two addons (NPC Charos)
	OUTFIT_AREAS = { 10, 15, 20 },
	-- titles "Dedicated Entrepreneur" (half of the areas) and "Globetrotter" (all of them)
	TITLE_HALF = 73,
	TITLE_ALL = 74,
	-- achievement of each main area
	ACHIEVEMENTS = {
		[1] = "Elven Woods",
		[2] = "Mummy's Dearest",
		[3] = "Long Live the Queen",
		[4] = "Daraman's Footsteps",
		[7] = "Stronghold of Edron",
		[8] = "Lizard Kingdom",
		[9] = "Realms of Dreams",
		[11] = "Trip to the Beach",
		[14] = "Dwarven Mines",
		[16] = "The Ogre Steppe",
		[17] = "Liberty Bay Watch",
		[19] = "King of the Jungle",
		[20] = "Glooth Punk",
		[22] = "Twisted Dreams",
		[23] = "Race to the Pole",
		[24] = "All Hail the King",
		[25] = "Jewel in the Swamp",
		[27] = "Ancient Splendor",
		[355] = "The Empire's Glory",
		[434] = "Snake Pit",
	},
	-- value of the mission "A Speck of Land" once every area is discovered
	SPECK_DONE = 100000,

	-- Summer Update 2026 (15.30): 100 for the first fully discovered area, up to 195 (5 for each other one)
	SPEED_FIRST_AREA = 100,
	SPEED_PER_AREA = 5,
	SPEED_MAX = 195,
	appliedSpeed = appliedSpeed,

	-- seconds before a raid in which the area and the subarea are announced to who has discovered the area
	RAID_AREA_NOTICE = 60 * 60,
	RAID_SUBAREA_NOTICE = 15 * 60,
	-- ASSUMED(15.40): the raid stays on the map for this long after its last wave
	RAID_ACTIVE_TIME = 30 * 60,

	-- percentage above 100 tells the client that the area cannot be explored (QML: percentExplored > 1)
	NOT_EXPLORABLE = 255,

	KV_SCOPE = "cyclopedia-map",

	-- Improved Respawn Rate: gold that an area needs to win and chance of one more area picked at random, once per
	-- server save (TibiaWiki, Cyclopedia: rules since the update 12.08, still listed for the current version)
	DONATION_THRESHOLD = 10000000,
	RANDOM_AREA_CHANCE = 33,
}

local areas = CyclopediaMapAreas.areas
-- last subarea sent with subtype 10, by player id (userdata takes no new fields)
local lastSubarea = {}
local subareas = CyclopediaMapAreas.subareas

function CyclopediaMap.isSupported(player)
	return player and player:getClient().version >= 1200
end

-- subareas of each main area that can be discovered (the ones with points in points_data.lua)
local explorableChildren = {}
for id, sub in pairs(subareas) do
	if CyclopediaMapPoints[id] and sub.parent ~= 0 then
		explorableChildren[sub.parent] = explorableChildren[sub.parent] or {}
		table.insert(explorableChildren[sub.parent], id)
	end
end

function CyclopediaMap.isDiscoverable(subareaId)
	local sub = subareas[subareaId]
	if not sub or not CyclopediaMapPoints[subareaId] then
		return false
	end
	local area = areas[sub.parent]
	return area ~= nil and area.flag == 0
end

-- runs of the rows of CyclopediaMapGrid, read when the row is needed for the first time
local gridRows = {}

local function gridRow(y)
	local row = gridRows[y]
	if not row then
		row = {}
		for first, width, id in string.gmatch(CyclopediaMapGrid[y] or "", "(%d+),(%d+),(%d+)") do
			row[#row + 1] = { tonumber(first), tonumber(width), tonumber(id) }
		end
		gridRows[y] = row
	end
	return row
end

-- ASSUMED(15.40): the pictures of the subareas have only one floor; the floors above and below follow the same shape
function CyclopediaMap.subareaAt(pos)
	for _, run in ipairs(gridRow(pos.y)) do
		if pos.x < run[1] then
			return nil
		elseif pos.x < run[1] + run[2] then
			return run[3]
		end
	end
	return nil
end

-- state ------------------------------------------------------------------------------------------------------------

local function kv(player)
	return player:kv():scoped(CyclopediaMap.KV_SCOPE)
end

local function splitNumbers(text)
	local list = {}
	for value in string.gmatch(text or "", "[^,]+") do
		list[#list + 1] = tonumber(value)
	end
	return list
end

function CyclopediaMap.getCompleted(player)
	local set = {}
	for _, id in ipairs(splitNumbers(kv(player):get("completed"))) do
		set[id] = true
	end
	return set
end

local function setCompleted(player, set)
	local ids = {}
	for id in pairs(set) do
		ids[#ids + 1] = id
	end
	table.sort(ids)
	kv(player):set("completed", table.concat(ids, ","))
end

function CyclopediaMap.getExploring(player)
	return tonumber(kv(player):get("exploring")) or 0
end

local function readPoints(text)
	local points = {}
	for entry in string.gmatch(text or "", "[^;]+") do
		local v = splitNumbers(entry)
		if #v == 4 then
			points[#points + 1] = { x = v[1], y = v[2], z = v[3], found = v[4] == 1 }
		end
	end
	return points
end

-- points of the subarea where each online player is, not to read them again every second: { subarea, points }
local currentPoints = {}

-- points of interest of a subarea: { x, y, z, found }; none before the first visit
function CyclopediaMap.getPoints(player, subareaId)
	local current = currentPoints[player:getId()]
	if current and current.subarea == subareaId then
		return current.points
	end
	return readPoints(kv(player):get("points-" .. subareaId))
end

local function countFound(points)
	local found = 0
	for _, p in ipairs(points) do
		if p.found then
			found = found + 1
		end
	end
	return math.min(found, CyclopediaMap.POINTS_PER_SUBAREA)
end

local function setPoints(player, subareaId, points)
	currentPoints[player:getId()] = nil
	local parts = {}
	for _, p in ipairs(points) do
		parts[#parts + 1] = string.format("%d,%d,%d,%d", p.x, p.y, p.z, p.found and 1 or 0)
	end
	kv(player):set("points-" .. subareaId, table.concat(parts, ";"))
end

local function setExploring(player, subareaId)
	kv(player):set("exploring", subareaId)
end

-- before the 15.30 rule only one subarea could be discovered at a time, with its points in a single key
local function convertOldPoints(player)
	local old = kv(player):get("points")
	if old then
		local exploring = CyclopediaMap.getExploring(player)
		if old ~= "" and exploring ~= 0 then
			kv(player):set("points-" .. exploring, old)
		end
		kv(player):remove("points")
	end
end

-- percentage of the explorable subareas of a main area that are complete, or NOT_EXPLORABLE
function CyclopediaMap.areaPercent(areaId, completed)
	local area = areas[areaId]
	local children = explorableChildren[areaId]
	if not area or area.flag ~= 0 or not children or #children == 0 then
		return CyclopediaMap.NOT_EXPLORABLE
	end
	local done = 0
	for _, id in ipairs(children) do
		if completed[id] then
			done = done + 1
		end
	end
	return math.floor(done * 100 / #children)
end

function CyclopediaMap.gradeOf(percent)
	if percent > 100 or percent < 30 then
		return CyclopediaMap.GRADE_NEWBIE
	elseif percent < 70 then
		return CyclopediaMap.GRADE_ONE
	elseif percent < 100 then
		return CyclopediaMap.GRADE_TWO
	end
	return CyclopediaMap.GRADE_FULLY_EXPLORED
end

-- main areas that the player has fully discovered, as a set, and their number
local function discoveredAreas(player)
	local completed = CyclopediaMap.getCompleted(player)
	local set, count = {}, 0
	for id in pairs(areas) do
		if CyclopediaMap.areaPercent(id, completed) == 100 then
			set[id] = true
			count = count + 1
		end
	end
	return set, count
end

function CyclopediaMap.speedBonus(areaCount)
	if areaCount == 0 then
		return 0
	end
	return math.min(CyclopediaMap.SPEED_MAX, CyclopediaMap.SPEED_FIRST_AREA + CyclopediaMap.SPEED_PER_AREA * (areaCount - 1))
end

-- senders: same order and sizes as Cyclopedia.readMapData in the OTClient --------------------------------------------

local function newMessage(subtype)
	local msg = NetworkMessage()
	msg:addByte(CyclopediaMap.OPCODE_DATA)
	msg:addByte(subtype)
	return msg
end

-- 1: u16 n x {u16 area, u8 grade, u8 percent}, u16 n x u16 unlocked subarea, u16 n x u16 unlockable subarea
function CyclopediaMap.sendDiscoveryData(player)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local completed = CyclopediaMap.getCompleted(player)
	local areaIds = {}
	for id in pairs(areas) do
		areaIds[#areaIds + 1] = id
	end
	table.sort(areaIds)

	local unlocked, unlockable = {}, {}
	for id in pairs(subareas) do
		if CyclopediaMap.isDiscoverable(id) then
			if completed[id] then
				unlocked[#unlocked + 1] = id
			else
				unlockable[#unlockable + 1] = id
			end
		end
	end
	table.sort(unlocked)
	table.sort(unlockable)

	local msg = newMessage(CyclopediaMap.DATA_DISCOVERY)
	msg:addU16(#areaIds)
	for _, id in ipairs(areaIds) do
		msg:addU16(id)
		local percent = CyclopediaMap.areaPercent(id, completed)
		msg:addByte(CyclopediaMap.gradeOf(percent))
		msg:addByte(percent)
	end
	msg:addU16(#unlocked)
	for _, id in ipairs(unlocked) do
		msg:addU16(id)
	end
	msg:addU16(#unlockable)
	for _, id in ipairs(unlockable) do
		msg:addU16(id)
	end
	msg:sendToPlayer(player)
end

-- 2: position, u8 change (adds or removes the raid of that position)
function CyclopediaMap.sendActiveRaid(player, position, change)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local msg = newMessage(CyclopediaMap.DATA_ACTIVE_RAID)
	msg:addPosition(position)
	msg:addByte(change)
	msg:sendToPlayer(player)
end

-- 3 and 4: u16 area (3) or subarea (4), u8 number of imminent raids. The client announces only a higher number
function CyclopediaMap.sendImminentRaids(player, id, count, subarea)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local msg = newMessage(subarea and CyclopediaMap.DATA_IMMINENT_RAID_SUBAREA or CyclopediaMap.DATA_IMMINENT_RAID_AREA)
	msg:addU16(id)
	msg:addByte(count)
	msg:sendToPlayer(player)
end

-- 5: u16 subarea, bool current, u8 number of points, u8 n x {position, u8 type}
-- "current" makes it the subarea being discovered, whose points are drawn on the map; without it the client only keeps
-- the numbers. Only the points of type VIEWPOINT_REACHED are counted
function CyclopediaMap.sendSubarea(player, subareaId)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local total, found = 0, {}
	if CyclopediaMap.getCompleted(player)[subareaId] then
		total = CyclopediaMap.POINTS_PER_SUBAREA
	elseif CyclopediaMap.isDiscoverable(subareaId) then
		total = CyclopediaMap.POINTS_PER_SUBAREA
		for _, p in ipairs(CyclopediaMap.getPoints(player, subareaId)) do
			if p.found then
				found[#found + 1] = p
			end
		end
	end

	local msg = newMessage(CyclopediaMap.DATA_SUBAREA)
	msg:addU16(subareaId)
	msg:addByte(CyclopediaMap.getExploring(player) == subareaId and 1 or 0)
	msg:addByte(total)
	msg:addByte(#found)
	for _, p in ipairs(found) do
		msg:addPosition(Position(p.x, p.y, p.z))
		msg:addByte(CyclopediaMap.VIEWPOINT_REACHED)
	end
	msg:sendToPlayer(player)
end

-- 6: position of the passage, u8 n x u16 subarea that it leads to
function CyclopediaMap.sendPassage(player, position, subareaIds)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local msg = newMessage(CyclopediaMap.DATA_PASSAGE)
	msg:addPosition(position)
	msg:addByte(#subareaIds)
	for _, id in ipairs(subareaIds) do
		msg:addU16(id)
	end
	msg:sendToPlayer(player)
end

-- 7: u8 n x {u16 subarea, u8 n x {u16 race, bool known, u8 occurrence}}
-- list = { { subarea = id, creatures = { { race = id, known = bool, occurrence = n } } } }
function CyclopediaMap.sendSubareaCreatures(player, list)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local msg = newMessage(CyclopediaMap.DATA_SUBAREA_CREATURES)
	msg:addByte(#list)
	for _, entry in ipairs(list) do
		msg:addU16(entry.subarea)
		msg:addByte(#entry.creatures)
		for _, creature in ipairs(entry.creatures) do
			msg:addU16(creature.race)
			msg:addByte(creature.known and 1 or 0)
			msg:addByte(creature.occurrence)
		end
	end
	msg:sendToPlayer(player)
end

-- 8: u16 race, bool known: sent by the C++ at the first kill (ProtocolGame::sendCyclopediaMapMonster)

-- 9: u64 gold needed for the Improved Respawn Rate, u8 n x {u16 area, bool improved, u64 gold donated}
function CyclopediaMap.sendDonations(player, threshold, list)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local msg = newMessage(CyclopediaMap.DATA_DONATIONS)
	msg:addU64(threshold)
	msg:addByte(#list)
	for _, entry in ipairs(list) do
		msg:addU16(entry.area)
		msg:addByte(entry.won and 1 or 0)
		msg:addU64(entry.donated)
	end
	msg:sendToPlayer(player)
end

-- 10: u16 subarea of the player; 11: u16 speed bonus
function CyclopediaMap.sendCurrentArea(player, subareaId)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local msg = newMessage(CyclopediaMap.DATA_CURRENT_AREA)
	msg:addU16(subareaId or 0)
	msg:sendToPlayer(player)
end

function CyclopediaMap.sendExplorationReward(player, speed)
	if not CyclopediaMap.isSupported(player) then
		return
	end
	local msg = newMessage(CyclopediaMap.DATA_EXPLORATION_REWARD)
	msg:addU16(speed)
	msg:sendToPlayer(player)
end

-- creatures and passages --------------------------------------------------------------------------------------------

-- { [subarea id] = { { race, occurrence } } }, built from the spawns of the map and from the raids
local subareaCreatures

function CyclopediaMap.getSubareaCreatures()
	if subareaCreatures then
		return subareaCreatures
	end
	local spawns = Game.getMonsterSpawns()
	if #spawns == 0 then
		return {} -- the map is still loading
	end
	local found = {}
	local function entry(subareaId, race)
		found[subareaId] = found[subareaId] or {}
		found[subareaId][race] = found[subareaId][race] or { spawns = 0, interval = math.huge }
		return found[subareaId][race]
	end
	for _, spawn in ipairs(spawns) do
		local subareaId = CyclopediaMap.subareaAt({ x = spawn[2], y = spawn[3] })
		if subareaId then
			local info = entry(subareaId, spawn[1])
			info.spawns = info.spawns + 1
			info.interval = math.min(info.interval, spawn[5])
		end
	end
	for _, raid in pairs(CyclopediaMap.getRaids()) do
		for _, name in ipairs(raid.monsters) do
			local monsterType = raid.subarea and MonsterType(name)
			-- only the creatures with a page in the Bestiary
			if monsterType and monsterType:raceId() ~= 0 and monsterType:Bestiaryclass() ~= "" then
				entry(raid.subarea, monsterType:raceId())
			end
		end
	end

	subareaCreatures = {}
	for subareaId, races in pairs(found) do
		local list = {}
		for race, info in pairs(races) do
			local occurrence = CyclopediaMap.OCCURRENCE_COMMON
			if info.spawns == 0 then
				occurrence = CyclopediaMap.OCCURRENCE_VARYING -- ASSUMED(15.40): it only comes with raids
			elseif info.spawns == 1 or info.interval >= CyclopediaMap.RARE_INTERVAL then
				occurrence = CyclopediaMap.OCCURRENCE_RARE
			end
			list[#list + 1] = { race = race, occurrence = occurrence }
		end
		table.sort(list, function(a, b)
			return a.race < b.race
		end)
		subareaCreatures[subareaId] = list
	end
	return subareaCreatures
end

-- the creatures of the subareas of a fully discovered area, in one message
local function sendAreaCreatures(player, areaId)
	local creatures = CyclopediaMap.getSubareaCreatures()
	local list = {}
	for _, id in ipairs(explorableChildren[areaId] or {}) do
		local entry = { subarea = id, creatures = {} }
		for _, creature in ipairs(creatures[id] or {}) do
			if #entry.creatures == 255 then
				break
			end
			entry.creatures[#entry.creatures + 1] = {
				race = creature.race,
				known = (player:getBestiaryKillCount(creature.race) or 0) > 0,
				occurrence = creature.occurrence,
			}
		end
		list[#list + 1] = entry
	end
	CyclopediaMap.sendSubareaCreatures(player, list)
end

local function sendAreaPassages(player, areaId)
	for _, passage in ipairs(CyclopediaMapPassages) do
		local position = Position(passage[1], passage[2], passage[3])
		local subareaId = CyclopediaMap.subareaAt(position)
		if subareaId and subareas[subareaId].parent == areaId then
			local targets = {}
			for i = 4, #passage do
				targets[#targets + 1] = passage[i]
			end
			CyclopediaMap.sendPassage(player, position, targets)
		end
	end
end

-- what an area shows from 70% and from 100% on
local function sendAreaRewards(player, areaId, completed)
	local grade = CyclopediaMap.gradeOf(CyclopediaMap.areaPercent(areaId, completed))
	if grade >= CyclopediaMap.GRADE_TWO then
		sendAreaPassages(player, areaId)
	end
	if grade == CyclopediaMap.GRADE_FULLY_EXPLORED then
		sendAreaCreatures(player, areaId)
	end
end

-- exploration ------------------------------------------------------------------------------------------------------

local function isFreeSpot(position)
	local tile = Tile(position)
	if not tile or not tile:isWalkable(true, false, true, true) then
		return false
	end
	return not tile:hasFlag(TILESTATE_TELEPORT)
end

local function isInView(p, position)
	return p.z == position.z and math.abs(p.x - position.x) <= CyclopediaMap.VIEW_X and math.abs(p.y - position.y) <= CyclopediaMap.VIEW_Y
end

-- The swirl of a point is an endless animation: it is sent once, when the point gets into the game window, and it stays
-- there until the server removes it. { [player id] = { [point] = true } }
local shownPoints = {}

local function hidePoint(player, p)
	local shown = shownPoints[player:getId()]
	if shown and shown[p] then
		shown[p] = nil
		Position(p.x, p.y, p.z):removeMagicEffect(CyclopediaMap.EFFECT_POINT, player)
	end
end

local function showPoint(player, p)
	local id = player:getId()
	shownPoints[id] = shownPoints[id] or {}
	if not shownPoints[id][p] then
		shownPoints[id][p] = true
		-- only this player sees the point
		Position(p.x, p.y, p.z):sendMagicEffect(CyclopediaMap.EFFECT_POINT, player)
	end
end

local function hidePoints(player)
	for p in pairs(shownPoints[player:getId()] or {}) do
		hidePoint(player, p)
	end
	shownPoints[player:getId()] = nil
end

-- points of interest of the character, picked from the fixed list of the subarea. They stay out of the game window
-- while there are others; kept = points that the character already has
local function generatePoints(player, subareaId, kept)
	local position = player:getPosition()
	local points, used, far, near = {}, {}, {}, {}
	for _, p in ipairs(kept or {}) do
		points[#points + 1] = p
		used[p.x .. "," .. p.y .. "," .. p.z] = true
	end
	for x, y, z in string.gmatch(CyclopediaMapPoints[subareaId], "(%d+),(%d+),(%d+)") do
		if not used[x .. "," .. y .. "," .. z] then
			local p = { x = tonumber(x), y = tonumber(y), z = tonumber(z), found = false }
			local list = isInView(p, position) and near or far
			table.insert(list, math.random(#list + 1), p)
		end
	end
	for _, list in ipairs({ far, near }) do
		for _, p in ipairs(list) do
			if #points >= CyclopediaMap.POINTS_GENERATED then
				return points
			end
			if isFreeSpot(Position(p.x, p.y, p.z)) then
				points[#points + 1] = p
			end
		end
	end
	return points
end

-- quest log "Measuring Tibia" --------------------------------------------------------------------------------------

local function questStorage()
	local version = Storage.Quest and Storage.Quest.U11_80
	local quest = version and version.MeasuringTibia
	return quest and quest.Questline and quest
end

-- quiet: without "Your questlog has been updated", for what changes at each subarea and each point
local function setQuestValue(player, key, value, quiet)
	if player:getStorageValue(key) ~= value then
		QuestLogMessageMuted = quiet
		player:setStorageValue(key, value)
		QuestLogMessageMuted = nil
	end
end

function CyclopediaMap.areaCount()
	local count = 0
	for id, area in pairs(areas) do
		if area.flag == 0 and explorableChildren[id] then
			count = count + 1
		end
	end
	return count
end

-- the number of the mission changes with the subarea and with each point, so that the quest tracker follows it
local function updateQuestLog(player, subareaId, found)
	local quest = questStorage()
	if not quest then
		return
	end
	local _, count = discoveredAreas(player)
	setQuestValue(player, quest.TheWideWorld, count)
	if count >= CyclopediaMap.areaCount() then
		setQuestValue(player, quest.ASpeckOfLand, CyclopediaMap.SPECK_DONE)
	elseif subareaId then
		setQuestValue(player, quest.ASpeckOfLand, subareaId * 10 + found, true)
	end
	setQuestValue(player, quest.Questline, 1, true)
end

-- ASSUMED(15.40): text of the mission
function CyclopediaMap.getSpeckOfLandText(player)
	local quest = questStorage()
	local value = quest and player:getStorageValue(quest.ASpeckOfLand) or -1
	if value >= CyclopediaMap.SPECK_DONE then
		return "You have discovered every subarea of Tibia."
	end
	local sub = subareas[math.floor(value / 10)]
	if not sub then
		return "Explore a subarea of Tibia to find its points of interest."
	end
	return string.format("You have found %d of %d points of interest in the subarea %s.", value % 10, CyclopediaMap.POINTS_PER_SUBAREA, sub.name)
end

-- rewards ----------------------------------------------------------------------------------------------------------

function CyclopediaMap.getDiscoveredCount(player)
	local _, count = discoveredAreas(player)
	return count
end

-- achievements and titles of the discovered areas; at login it also gives the ones earned before they existed here
local function giveRewards(player)
	local discovered, count = discoveredAreas(player)
	for areaId in pairs(discovered) do
		local name = CyclopediaMap.ACHIEVEMENTS[areaId]
		if name and not player:hasAchievement(name) then
			player:addAchievement(name)
		end
	end
	local total = CyclopediaMap.areaCount()
	if count * 2 >= total then
		player:addTitle(CyclopediaMap.TITLE_HALF)
	end
	if count >= total then
		player:addTitle(CyclopediaMap.TITLE_ALL)
	end
end

-- subarea that this player can still discover
local function isPending(player, subareaId)
	return CyclopediaMap.isDiscoverable(subareaId) and not CyclopediaMap.getCompleted(player)[subareaId]
end

-- 15.30: every subarea is active, without "Start Discovering". The points appear at the first visit
local function enterSubarea(player, subareaId)
	if not isPending(player, subareaId) then
		return
	end
	local points = CyclopediaMap.getPoints(player, subareaId)
	if #points < CyclopediaMap.POINTS_GENERATED then
		local complete = generatePoints(player, subareaId, points)
		if #complete == 0 then
			return
		elseif #complete > #points then
			points = complete
			setPoints(player, subareaId, points)
		end
	end
	if CyclopediaMap.getExploring(player) ~= subareaId then
		setExploring(player, subareaId)
	end
	currentPoints[player:getId()] = { subarea = subareaId, points = points }
	CyclopediaMap.sendSubarea(player, subareaId)
	updateQuestLog(player, subareaId, countFound(points))
	player:sendTextMessage(MESSAGE_FAILURE, "You entered the subarea you have selected for discovery.")
end

local function leaveSubarea(player, subareaId)
	hidePoints(player)
	currentPoints[player:getId()] = nil
	if isPending(player, subareaId) then
		player:sendTextMessage(MESSAGE_FAILURE, "You left the subarea you have selected for discovery.")
	end
end

-- "Reset Points of Interest": new points, none of them found
function CyclopediaMap.resetPoints(player, subareaId)
	if not isPending(player, subareaId) then
		return false
	end
	local points = generatePoints(player, subareaId)
	if #points == 0 then
		return false
	end
	setPoints(player, subareaId, points)
	if lastSubarea[player:getId()] == subareaId then
		hidePoints(player)
		currentPoints[player:getId()] = { subarea = subareaId, points = points }
	end
	if CyclopediaMap.getExploring(player) == subareaId then
		updateQuestLog(player, subareaId, 0)
	end
	CyclopediaMap.sendSubarea(player, subareaId)
	return true
end

-- the bonus works only inside the discovered areas
local function updateSpeed(player, subareaId)
	local id = player:getId()
	local speed = 0
	if subareas[subareaId] then
		local discovered, count = discoveredAreas(player)
		if discovered[subareas[subareaId].parent] then
			speed = CyclopediaMap.speedBonus(count)
		end
	end
	local current = appliedSpeed[id] or 0
	if speed ~= current then
		player:changeSpeed(speed - current)
		appliedSpeed[id] = speed ~= 0 and speed or nil
	end
end

local function completeSubarea(player, subareaId)
	hidePoints(player)
	local completed = CyclopediaMap.getCompleted(player)
	local areaId = subareas[subareaId].parent
	completed[subareaId] = true
	setCompleted(player, completed)
	setExploring(player, 0)
	kv(player):remove("points-" .. subareaId)
	currentPoints[player:getId()] = nil
	updateQuestLog(player, subareaId, CyclopediaMap.POINTS_PER_SUBAREA)
	CyclopediaMap.sendSubarea(player, subareaId)
	CyclopediaMap.sendDiscoveryData(player)

	-- info banners (0x75): the subarea, and the area once none of its subareas is left
	player:sendGameEvent(GAME_EVENT_SUBAREA_UNLOCKED, subareaId)
	if CyclopediaMap.areaPercent(areaId, completed) == 100 then
		player:sendGameEvent(GAME_EVENT_AREA_UNLOCKED, areaId)
		giveRewards(player)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, CyclopediaMap.MESSAGE_POINT_FOUND)
		local _, count = discoveredAreas(player)
		if count == CyclopediaMap.OUTFIT_AREAS[1] then
			player:sendTextMessage(MESSAGE_GAME_HIGHLIGHT, "Awesome! You have already discovered 10 areas completely! Go and find Charos. He might have a little reward for such an ambitious discoverer like you.")
		end
		CyclopediaMap.sendExplorationReward(player, CyclopediaMap.speedBonus(count))
		updateSpeed(player, lastSubarea[player:getId()] or 0)
		CyclopediaMap.sendRaidNotices(player)
	else
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, string.format("Congratulations! You discovered subarea %s completely!", subareas[subareaId].name))
	end
	sendAreaRewards(player, areaId, completed)
end

-- distance from a point to the straight line between the last position and the current one: a fast character walks
-- several tiles between two checks
local function isOnTheWay(p, from, to)
	if p.z ~= to.z then
		return false
	end
	local range = CyclopediaMap.FIND_RANGE
	local steps = 1
	if from and from.z == to.z then
		steps = math.max(math.abs(to.x - from.x), math.abs(to.y - from.y), 1)
	end
	if steps == 1 or steps > CyclopediaMap.MAX_STEP then
		return math.abs(p.x - to.x) <= range and math.abs(p.y - to.y) <= range
	end
	for i = 0, steps do
		local x = math.floor(from.x + (to.x - from.x) * i / steps + 0.5)
		local y = math.floor(from.y + (to.y - from.y) * i / steps + 0.5)
		if math.abs(p.x - x) <= range and math.abs(p.y - y) <= range then
			return true
		end
	end
	return false
end

-- position of each player at the last check
local lastPosition = {}

-- called by the player think event: current area and subarea
function CyclopediaMap.onPlayerThink(player)
	local id = player:getId()
	local subareaId = CyclopediaMap.subareaAt(player:getPosition()) or 0
	if lastSubarea[id] ~= subareaId then
		if lastSubarea[id] then
			leaveSubarea(player, lastSubarea[id])
		end
		lastSubarea[id] = subareaId
		CyclopediaMap.sendCurrentArea(player, subareaId)
		updateSpeed(player, subareaId)
		enterSubarea(player, subareaId)
	end
end

-- points of interest shown and reached
local function checkPoints(player, current)
	local id = player:getId()
	local subareaId = current.subarea
	local position = player:getPosition()
	local before = lastPosition[id]
	lastPosition[id] = position
	local changed = false
	for _, p in ipairs(current.points) do
		if not p.found then
			if isOnTheWay(p, before, position) then
				p.found = true
				changed = true
				hidePoint(player, p)
				Position(p.x, p.y, p.z):sendMagicEffect(CyclopediaMap.EFFECT_POINT_FOUND, player)
			elseif isInView(p, position) then
				showPoint(player, p)
			else
				hidePoint(player, p)
			end
		end
	end
	if not changed then
		return
	end
	local found = countFound(current.points)
	if found >= math.min(CyclopediaMap.POINTS_PER_SUBAREA, #current.points) then
		completeSubarea(player, subareaId)
	else
		setPoints(player, subareaId, current.points)
		currentPoints[id] = current
		updateQuestLog(player, subareaId, found)
		CyclopediaMap.sendSubarea(player, subareaId)
		player:sendTextMessage(MESSAGE_EVENT_ADVANCE, CyclopediaMap.MESSAGE_POINT_FOUND)
	end
end

-- called several times per second, only for who is inside a subarea that is still being discovered
function CyclopediaMap.updatePoints()
	local ids = {}
	for id in pairs(currentPoints) do
		ids[#ids + 1] = id
	end
	for _, id in ipairs(ids) do
		local player = Player(id)
		if player then
			checkPoints(player, currentPoints[id])
		else
			currentPoints[id] = nil
			shownPoints[id] = nil
			lastPosition[id] = nil
		end
	end
end

function CyclopediaMap.onLogin(player)
	shownPoints[player:getId()] = nil
	-- the speed of the character starts again at each login
	lastSubarea[player:getId()] = nil
	appliedSpeed[player:getId()] = nil
	currentPoints[player:getId()] = nil
	lastPosition[player:getId()] = nil
	convertOldPoints(player)
	giveRewards(player)
	updateQuestLog(player)
	CyclopediaMap.sendDiscoveryData(player)
	CyclopediaMap.sendDonationList(player)

	local completed = CyclopediaMap.getCompleted(player)
	for areaId in pairs(areas) do
		sendAreaRewards(player, areaId, completed)
	end
	local _, count = discoveredAreas(player)
	CyclopediaMap.sendExplorationReward(player, CyclopediaMap.speedBonus(count))
	CyclopediaMap.sendActiveRaids(player)
	CyclopediaMap.sendRaidNotices(player)
end

function CyclopediaMap.onLogout(player)
	shownPoints[player:getId()] = nil
	currentPoints[player:getId()] = nil
	lastPosition[player:getId()] = nil
	lastSubarea[player:getId()] = nil
	appliedSpeed[player:getId()] = nil
end

-- raids ------------------------------------------------------------------------------------------------------------
-- The map shows the raids that are running. Who has fully discovered the area is told about its raids of the next hour
-- and, 15 minutes before, about the exact subarea.

-- starts known by other scripts (raids_schedule.lua): { [raid name] = os.time() of the start }
local scheduledRaids = {}
-- raids on the map now: { [raid name] = { position, ends } }
local activeRaids = {}
-- last numbers sent: { area = { [id] = n }, subarea = { [id] = n } }
local notices = { area = {}, subarea = {} }
local raidPlaces = {}

-- raids that a script starts by itself: { [name] = { position, monsters, running, startsAt } }
CyclopediaMap.eventRaids = {}

function CyclopediaMap.scheduleRaid(name, startTime)
	scheduledRaids[name] = startTime
end

-- position of a Lua raid: the one of its zone nearest to the centre
local function zonePosition(zone)
	local positions = zone and zone:getPositions() or {}
	if #positions == 0 then
		return nil
	end
	local x, y = 0, 0
	for _, position in ipairs(positions) do
		x, y = x + position.x, y + position.y
	end
	x, y = x / #positions, y / #positions
	local best, distance
	for _, position in ipairs(positions) do
		local current = (position.x - x) ^ 2 + (position.y - y) ^ 2
		if not distance or current < distance then
			best, distance = position, current
		end
	end
	return best
end

-- every raid: { [name] = { position, subarea, area, monsters, running, startsAt } }
function CyclopediaMap.getRaids()
	local raids, now = {}, os.time()
	for _, raid in ipairs(Game.getRaids()) do
		local info = { monsters = {}, running = raid.running, announced = raid.announced }
		for _, spawn in ipairs(raid.spawns) do
			info.monsters[#info.monsters + 1] = spawn.name
			info.position = info.position or spawn.position
		end
		info.startsAt = raid.startsIn and now + raid.startsIn
		raids[raid.name] = info
	end
	for name, raid in pairs(Raid.registry) do
		if raidPlaces[name] == nil then
			raidPlaces[name] = zonePosition(raid:getZone()) or false
		end
		raids[name] = {
			monsters = raid.monsterNames or {},
			position = raidPlaces[name] or nil,
			running = raid.currentStage ~= Encounter.unstarted,
			startsAt = raid:getPlannedStart(),
			announced = raid.announced,
		}
	end
	for name, raid in pairs(CyclopediaMap.eventRaids) do
		-- those of the festivals always give a warning
		raid.announced = true
		raids[name] = raid
	end
	for name, raid in pairs(raids) do
		raid.startsAt = raid.startsAt or scheduledRaids[name]
		raid.subarea = raid.position and CyclopediaMap.subareaAt(raid.position)
		raid.area = raid.subarea and subareas[raid.subarea].parent
	end
	return raids
end

function CyclopediaMap.sendActiveRaids(player)
	for _, raid in pairs(activeRaids) do
		CyclopediaMap.sendActiveRaid(player, raid.position, CyclopediaMap.RAID_ADD)
	end
end

-- all the notices that this player can see
function CyclopediaMap.sendRaidNotices(player)
	local discovered = discoveredAreas(player)
	for areaId, count in pairs(notices.area) do
		if discovered[areaId] then
			CyclopediaMap.sendImminentRaids(player, areaId, count, false)
		end
	end
	for subareaId, count in pairs(notices.subarea) do
		if discovered[subareas[subareaId].parent] then
			CyclopediaMap.sendImminentRaids(player, subareaId, count, true)
		end
	end
end

local function updateActiveRaids(raids, now)
	local changes = {}
	for name, raid in pairs(raids) do
		if raid.running and raid.position then
			if not activeRaids[name] then
				activeRaids[name] = { position = raid.position }
				changes[#changes + 1] = { raid.position, CyclopediaMap.RAID_ADD }
			end
			activeRaids[name].ends = now + CyclopediaMap.RAID_ACTIVE_TIME
		end
	end
	for name, raid in pairs(activeRaids) do
		if raid.ends <= now then
			activeRaids[name] = nil
			changes[#changes + 1] = { raid.position, CyclopediaMap.RAID_REMOVE }
		end
	end
	for _, change in ipairs(changes) do
		for _, player in ipairs(Game.getPlayers()) do
			CyclopediaMap.sendActiveRaid(player, change[1], change[2])
		end
	end
end

-- raids of the next hour by area, and of the next 15 minutes by subarea
local function countNotices(raids, now)
	local counts = { area = {}, subarea = {} }
	for _, raid in pairs(raids) do
		local left = raid.startsAt and raid.area and not raid.running and raid.startsAt - now
		if left and left <= CyclopediaMap.RAID_AREA_NOTICE and left > 0 then
			counts.area[raid.area] = (counts.area[raid.area] or 0) + 1
			-- a raid below the ground floor never tells its subarea (TibiaWiki)
			if left <= CyclopediaMap.RAID_SUBAREA_NOTICE and raid.position.z <= CyclopediaMap.GROUND_FLOOR then
				counts.subarea[raid.subarea] = (counts.subarea[raid.subarea] or 0) + 1
			end
		end
	end
	return counts
end

-- called every few seconds: raids that started or ended and notices that changed
function CyclopediaMap.updateRaids()
	local raids, now = CyclopediaMap.getRaids(), os.time()
	-- a raid without a warning is a surprise: the map tells nothing about it (TibiaQA)
	-- ASSUMED(15.40): not even while it is running
	for name, raid in pairs(raids) do
		if not raid.announced then
			raids[name] = nil
		end
	end
	updateActiveRaids(raids, now)

	local counts = countNotices(raids, now)
	local changes = {}
	for _, kind in ipairs({ "area", "subarea" }) do
		for id, count in pairs(counts[kind]) do
			if notices[kind][id] ~= count then
				changes[#changes + 1] = { id = id, count = count, subarea = kind == "subarea" }
			end
		end
		for id in pairs(notices[kind]) do
			if not counts[kind][id] then
				changes[#changes + 1] = { id = id, count = 0, subarea = kind == "subarea" }
			end
		end
	end
	notices = counts
	if #changes == 0 then
		return
	end
	for _, player in ipairs(Game.getPlayers()) do
		local discovered = discoveredAreas(player)
		for _, change in ipairs(changes) do
			if discovered[change.subarea and subareas[change.id].parent or change.id] then
				CyclopediaMap.sendImminentRaids(player, change.id, change.count, change.subarea)
			end
		end
	end
end

-- Improved Respawn Rate --------------------------------------------------------------------------------------------
-- One area wins with the gold donated (the highest total, from the threshold on) and, by chance, one more is picked at
-- random. Both last until the next server save. An improved area takes no donation and cannot be picked again, so it
-- never repeats on the next day. The gold of the areas that did not win stays for the following days.

local function globalKV()
	return KV.scoped(CyclopediaMap.KV_SCOPE)
end

local function canImproveRespawn(areaId)
	local area = areas[areaId]
	return area ~= nil and area.flag == 0 and explorableChildren[areaId] ~= nil
end

local function sortedRespawnAreas()
	local ids = {}
	for id in pairs(areas) do
		if canImproveRespawn(id) then
			ids[#ids + 1] = id
		end
	end
	table.sort(ids)
	return ids
end

function CyclopediaMap.getDonated(areaId)
	return tonumber(globalKV():get("donated-" .. areaId)) or 0
end

-- areas improved now: { [area id] = true }
function CyclopediaMap.getImprovedAreas()
	local set = {}
	for _, id in ipairs(splitNumbers(globalKV():get("improved"))) do
		set[id] = true
	end
	return set
end

-- number of the day that began at the last server save
function CyclopediaMap.serverSaveDay(now)
	now = now or os.time()
	local hour, minute, second = configManager.getString(configKeys.GLOBAL_SERVER_SAVE_TIME):match("(%d+):(%d+):?(%d*)")
	local date = os.date("*t", now - (tonumber(hour) or 6) * 3600 - (tonumber(minute) or 0) * 60 - (tonumber(second) or 0))
	return date.year * 10000 + date.month * 100 + date.day
end

-- picks the areas of the new day; previous = areas improved on the day that ended
function CyclopediaMap.pickImprovedAreas(previous)
	local winner, highest
	local candidates = {}
	for _, id in ipairs(sortedRespawnAreas()) do
		if not previous[id] then
			candidates[#candidates + 1] = id
			local donated = CyclopediaMap.getDonated(id)
			if donated >= CyclopediaMap.DONATION_THRESHOLD and (not highest or donated > highest) then
				winner, highest = id, donated
			end
		end
	end

	local picked = {}
	if winner then
		picked[#picked + 1] = winner
		globalKV():set("donated-" .. winner, 0)
		for index, id in ipairs(candidates) do
			if id == winner then
				table.remove(candidates, index)
				break
			end
		end
	end
	if #candidates > 0 and math.random(100) <= CyclopediaMap.RANDOM_AREA_CHANCE then
		picked[#picked + 1] = candidates[math.random(#candidates)]
	end
	return picked
end

-- tells the spawns which rectangles of the map are improved
function CyclopediaMap.applyImprovedAreas()
	local improved = CyclopediaMap.getImprovedAreas()
	local rects, names = {}, {}
	if next(improved) then
		for _, sub in pairs(subareas) do
			for _, rect in ipairs(sub.rects or {}) do
				rects[#rects + 1] = { rect[1], rect[2], rect[3], rect[4], rect[5], improved[sub.parent] == true }
			end
		end
		for id in pairs(improved) do
			names[#names + 1] = areas[id] and areas[id].name or tostring(id)
		end
	end
	local spawns = Game.setRespawnAreas(rects)
	if #names > 0 then
		logger.info("Improved Respawn Rate: {} ({} spawns)", table.concat(names, ", "), spawns)
	end
end

-- called at startup and every minute: changes the areas once per server save
function CyclopediaMap.updateImprovedAreas()
	local day = CyclopediaMap.serverSaveDay()
	if tonumber(globalKV():get("day")) == day then
		return false
	end
	globalKV():set("day", day)
	globalKV():set("improved", table.concat(CyclopediaMap.pickImprovedAreas(CyclopediaMap.getImprovedAreas()), ","))
	return true
end

function CyclopediaMap.sendDonationList(player)
	local improved = CyclopediaMap.getImprovedAreas()
	local list = {}
	for _, id in ipairs(sortedRespawnAreas()) do
		list[#list + 1] = { area = id, won = improved[id] == true, donated = CyclopediaMap.getDonated(id) }
	end
	CyclopediaMap.sendDonations(player, CyclopediaMap.DONATION_THRESHOLD, list)
end

function CyclopediaMap.donate(player, areaId, amount)
	if amount <= 0 or not canImproveRespawn(areaId) then
		return false
	end
	if CyclopediaMap.getImprovedAreas()[areaId] then
		player:sendTextMessage(MESSAGE_FAILURE, "This area already has the Improved Respawn Rate.")
		return false
	end
	if not player:removeMoneyBank(amount) then
		player:sendTextMessage(MESSAGE_FAILURE, "You do not have enough gold.")
		return false
	end
	globalKV():set("donated-" .. areaId, CyclopediaMap.getDonated(areaId) + amount)

	-- "Areas of Effect": 1 million gold in total, in any areas
	local achievements = player:kv():scoped("achievements")
	local donated = (achievements:get("map-donations") or 0) + amount
	achievements:set("map-donations", math.min(donated, 1000000))
	if donated >= 1000000 and not player:hasAchievement("Areas of Effect") then
		player:addAchievement("Areas of Effect")
	end

	logger.info("[CyclopediaMap] {} donated {} gold to {}", player:getName(), amount, areas[areaId].name)
	for _, online in ipairs(Game.getPlayers()) do
		CyclopediaMap.sendDonationList(online)
	end
	return true
end

-- 0xDB: u8 action, then u16 (0 and 2) or u16 + u32 (1)  (15.40 client.exe 0x140687a10)
function CyclopediaMap.parseAction(player, msg)
	local action = msg:getByte()
	if action == CyclopediaMap.ACTION_RESET_POINTS then
		CyclopediaMap.resetPoints(player, msg:getU16())
	elseif action == CyclopediaMap.ACTION_GET_PROGRESS then
		local subareaId = msg:getU16()
		if subareas[subareaId] then
			CyclopediaMap.sendSubarea(player, subareaId)
		end
	elseif action == CyclopediaMap.ACTION_DONATE then
		local areaId = msg:getU16()
		CyclopediaMap.donate(player, areaId, msg:getU32())
	end
end
