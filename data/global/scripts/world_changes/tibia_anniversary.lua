-- Tibia Anniversary. TibiaAnniversaryActive comes from the script of the event (data/json/eventscheduler/scripts).
-- From the wiki: during the event Cyclopes, Wolves, Trolls and Bears drop old rags. When 30 of them have been used on the sewing
-- table of the sorcerer guild of Thais, pinata dragons appear in many places around Thais for one hour, and everybody gets 15% more
-- experience in that hour.
-- ASSUMED(15.40): the chance of the old rag, that a killed dragon comes back after some minutes, and that the rags used during a
-- party count for the next one.
TibiaAnniversary = TibiaAnniversary or {}
local Event = TibiaAnniversary

Event.config = {
	rag = 24415,
	ragChance = 5000, -- in 100000
	ragMonsters = { "Cyclops", "Wolf", "Troll", "Bear" },
	table = { item = 24414, position = Position(32300, 32261, 7) },
	ragsNeeded = 30,
	partyTime = 60 * 60, -- seconds
	refill = 15 * 60, -- seconds between the returns of the killed dragons
	experience = 115, -- percent
	dragon = "Pinata Dragon",
	message = "Strange cuddly dragons are seen all around Thais... Partytime!",
	positions = {
		Position(32276, 32280, 7),
		Position(32240, 32277, 7),
		Position(32264, 32306, 7),
		Position(32263, 32325, 7),
		Position(32238, 32332, 7),
		Position(32236, 32345, 7),
		Position(32267, 32353, 7),
		Position(32248, 32366, 7),
		Position(32271, 32377, 7),
		Position(32286, 32411, 7),
		Position(32319, 32402, 7),
		Position(32333, 32383, 7),
		Position(32361, 32385, 7),
		Position(32321, 32411, 7),
		Position(32349, 32411, 7),
		Position(32373, 32422, 7),
		Position(32386, 32406, 7),
		Position(32393, 32391, 7),
		Position(32383, 32373, 7),
		Position(32417, 32371, 7),
		Position(32429, 32394, 7),
		Position(32302, 32378, 7),
		Position(32292, 32358, 7),
		Position(32328, 32353, 7),
		Position(32368, 32346, 7),
		Position(32393, 32344, 7),
		Position(32445, 32334, 7),
		Position(32417, 32336, 7),
		Position(32390, 32324, 7),
		Position(32360, 32316, 7),
		Position(32353, 32332, 7),
		Position(32328, 32341, 7),
		Position(32333, 32315, 7),
		Position(32300, 32326, 7),
		Position(32445, 32290, 7),
		Position(32468, 32272, 7),
		Position(32487, 32251, 7),
		Position(32505, 32237, 7),
		Position(32479, 32217, 7),
		Position(32465, 32200, 7),
		Position(32454, 32188, 7),
		Position(32453, 32158, 7),
		Position(32481, 32174, 7),
		Position(32503, 32194, 7),
		Position(32515, 32181, 7),
		Position(32498, 32142, 7),
		Position(32517, 32141, 7),
		Position(32518, 32106, 7),
		Position(32529, 32088, 6),
		Position(32529, 32088, 7),
		Position(32481, 32110, 7),
		Position(32467, 32107, 7),
		Position(32430, 32136, 7),
		Position(32439, 32114, 7),
		Position(32424, 32100, 7),
		Position(32400, 32106, 7),
		Position(32373, 32107, 7),
		Position(32384, 32119, 7),
		Position(32340, 32117, 7),
		Position(32293, 32115, 7),
		Position(32261, 32117, 7),
		Position(32243, 32113, 7),
		Position(32232, 32124, 7),
		Position(32224, 32114, 7),
		Position(32277, 32139, 7),
		Position(32269, 32156, 7),
		Position(32296, 32170, 7),
		Position(32313, 32133, 7),
		Position(32322, 32157, 7),
		Position(32345, 32154, 7),
		Position(32418, 32355, 7),
		Position(32292, 32277, 7),
		Position(32389, 32302, 7),
		Position(32413, 32272, 7),
	},
}

local config = Event.config

local function storage()
	return kv.scoped("tibia-anniversary")
end

function Event.getRags()
	return tonumber(storage():get("rags")) or 0
end

local function setExperience(factor)
	SCHEDULE_EXP_RATE = math.floor(SCHEDULE_EXP_RATE * factor + 0.5)
	if configManager.getBoolean(configKeys.XP_DISPLAY_MODE) then
		for _, player in ipairs(Game.getPlayers()) do
			player:setBaseXpGain(math.floor(player:getBaseXpGain() * factor + 0.5))
		end
	end
end

-- Puts a dragon in every place that has none
---@return number how many appeared
function Event.fill()
	local created = 0
	for index, position in ipairs(config.positions) do
		local id = Event.dragons[index]
		if not (id and Monster(id)) then
			local dragon = Game.createMonster(config.dragon, position, false, true)
			if dragon then
				Event.dragons[index] = dragon:getId()
				created = created + 1
			end
		end
	end
	return created
end

function Event.stopParty()
	if not Event.dragons then
		return
	end
	for _, id in pairs(Event.dragons) do
		local dragon = Monster(id)
		if dragon then
			dragon:getPosition():sendMagicEffect(CONST_ME_POFF)
			dragon:remove()
		end
	end
	Event.dragons = nil
	setExperience(100 / config.experience)
	Event.checkRags()
end

function Event.startParty()
	if Event.dragons then
		return false
	end
	Event.dragons = {}
	Game.broadcastMessage(config.message, MESSAGE_EVENT_ADVANCE)
	Event.fill()
	setExperience(config.experience / 100)
	for time = config.refill, config.partyTime - 1, config.refill do
		addEvent(function()
			if Event.dragons then
				Event.fill()
			end
		end, time * 1000)
	end
	addEvent(Event.stopParty, config.partyTime * 1000)
	return true
end

function Event.checkRags()
	local rags = Event.getRags()
	if rags >= config.ragsNeeded and Event.startParty() then
		storage():set("rags", rags - config.ragsNeeded)
	end
end

function Event.addRag()
	storage():set("rags", Event.getRags() + 1)
	Event.checkRags()
end

local rag = Action()
function rag.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	if not TibiaAnniversaryActive or not target or not target:isItem() or target:getId() ~= config.table.item then
		return false
	end
	item:remove(1)
	toPosition:sendMagicEffect(CONST_ME_MAGIC_GREEN)
	Event.addRag()
	return true
end
rag:id(config.rag)
rag:register()

function Event.prepare()
	for _, name in ipairs(config.ragMonsters) do
		MonsterType(name):createLoot({ { id = config.rag, chance = config.ragChance } })
	end
	Game.createItem(config.table.item, 1, config.table.position)
	Event.checkRags()
end

local startup = GlobalEvent("TibiaAnniversaryStartup")
function startup.onStartup()
	if TibiaAnniversaryActive then
		Event.prepare()
	end
	return true
end
startup:register()
