-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What scripts of Canary exchange with the client by themselves: messages they
-- build, windows with a text, and the modules that answer to it.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old, own = classes.old, classes.own

local floor, char, byte = math.floor, string.char, string.byte

-------------------------------------------------------------------- messages

local NetworkMessage, message_meta
NetworkMessage, message_meta = classes.make("NetworkMessage", nil, function()
	return setmetatable({ parts = {}, received = "", at = 1 }, message_meta)
end)
message_meta.has_objects = true

local function little(value, size)
	value = floor(tonumber(value) or 0)
	-- Negative ones come out right by themselves, as both round down. Adding
	-- 2^64 to them would lose their last digits.
	local bytes = {}
	for index = 1, size do
		bytes[index] = char(value % 256)
		value = floor(value / 256)
	end
	return table.concat(bytes)
end

for name, size in pairs({
	addByte = 1, addU16 = 2, addU32 = 4, addU64 = 8, add8 = 1, add16 = 2, add32 = 4, add64 = 8,
}) do
	NetworkMessage[name] = function(self, value)
		table.insert(self.parts, little(value, size))
		return true
	end
end

function NetworkMessage:addString(text)
	text = tostring(text or "")
	table.insert(self.parts, little(#text, 2) .. text)
	return true
end

function NetworkMessage:addPosition(position)
	local x, y, z = classes.xyz(position)
	table.insert(self.parts, little(x, 2) .. little(y, 2) .. little(z, 1))
	return true
end

-- Three decimals, as the client expects them.
function NetworkMessage:addDouble(value)
	local places = 3
	table.insert(self.parts, char(places) .. little(floor(value * 10 ^ places + 0.5) + 0x7FFFFFFF, 4))
	return true
end

function NetworkMessage:reset()
	self.parts = {}
	return true
end
NetworkMessage.delete = NetworkMessage.reset

function NetworkMessage:sendToPlayer(player)
	return player ~= nil and native.send(player, table.concat(self.parts))
end

-- What is not there is zero, as in Canary.
local function taken(self, size)
	local text = self.received:sub(self.at, self.at + size - 1)
	self.at = self.at + size
	return text
end

for name, size in pairs({ getByte = 1, getU16 = 2, getU32 = 4, getU64 = 8 }) do
	NetworkMessage[name] = function(self)
		local text, value = taken(self, size), 0
		if #text < size then
			return 0
		end
		for index = size, 1, -1 do
			value = value * 256 + byte(text, index)
		end
		return value
	end
end

function NetworkMessage:getString()
	return taken(self, self:getU16())
end

function NetworkMessage:getPosition()
	return Position(self:getU16(), self:getU16(), self:getByte())
end

function NetworkMessage:getUnreadBytes()
	return math.max(0, #self.received - self.at + 1)
end

function NetworkMessage:skipBytes(count)
	self.at = math.max(1, self.at + count)
	return true
end

local function send(player, opcode, ...)
	return native.send(player, char(opcode) .. table.concat({ ... }))
end

local function text_of(text)
	text = tostring(text)
	return little(#text, 2) .. text
end

---------------------------------------------------------------- what comes in

local modules = {} -- by opcode
local own_answers = {
	[0xF0] = function(player)
		parts.callbacks("playerOnRequestQuestLog", player)
	end,
	[0xF1] = function(player, message)
		parts.callbacks("playerOnRequestQuestLine", player, message:getU16())
	end,
	[0xF9] = function(player, message)
		local number, button, choice = message:getU32(), message:getByte(), message:getByte()
		parts.each_event(player, "modalwindow", function(run)
			run(player, number, button, choice)
		end)
	end,
}

function kinetix.hooks.packet(who, opcode, received)
	local message = NetworkMessage()
	message.received = received
	if own_answers[opcode] then
		own_answers[opcode](old(who), message)
		return true
	end
	local module = modules[opcode]
	if not module or not kinetix.can_run(module.number) then
		return false
	end
	-- Those who ask too often are not answered.
	if module.pause > 0 then
		local number = native.creature(who, "number")
		local now = native.now()
		if (module.heard[number] or 0) > now then
			return true
		end
		module.heard[number] = now + module.pause
	end
	kinetix.run(module.number, old(who), message, opcode)
	return true
end

-- Reads the list of modules and runs each of their files once.
function parts.load_modules(folder, run)
	local list = native.read(folder .. "/modules.xml")
	local answers = {}
	for tag in (list or ""):gsub("<!%-%-.-%-%->", ""):gmatch("<module%s+(.-)/?>") do
		local opcode, file = tonumber(tag:match('byte="(%d+)"')), tag:match('script="([^"]+)"')
		-- The engine dresses hirelings itself.
		local ours = file == "hirelings/hireling_module.lua"
		if tag:match('type="recvbyte"') and opcode and file and not ours then
			if answers[file] == nil then
				onRecvbyte = nil
				run(folder .. "/scripts/" .. file)
				local answer = rawget(_G, "onRecvbyte")
				answers[file] = answer and kinetix.keep(answer) or false
				onRecvbyte = nil
			end
			if answers[file] then
				modules[opcode] = {
					number = answers[file], pause = tonumber(tag:match('delay="(%d+)"')) or 0, heard = {},
				}
			end
		end
	end
end

kinetix.listen("logout", function(who)
	local number = native.creature(who, "number")
	for _, module in pairs(modules) do
		module.heard[number] = nil
	end
end, function() end)

--------------------------------------------------------------------- windows

function Player:showTextDialog(value, text)
	local kind = type(value) == "userdata" and native.item(value, "type") or classes.type_of(value)
	if not kind then
		return false
	end
	text = text or type(value) == "userdata" and native.attribute(value, "text") or ""
	native.show_text(self, kind, tostring(text))
	return true
end

function Player:popupFYI(text)
	return send(self, 0x15, text_of(text))
end

function Player:sendTutorial(number)
	return send(self, 0xDC, char(number))
end

-- Counts for the hunt of the player and of its party.
function Player:updateSupplyTracker(item)
	local kind = native.item(item, "type")
	if not kind then
		return false
	end
	native.note_supply(self, kind)
	return true
end

-- The engine itself tells everyone who hunted a monster what it left.
function Player:updateKillTracker() end

-- Food still in effect; only the character page of the Cyclopedia, which this
-- server does not have yet, would tell it.
function Player:updateFood() end

local ModalWindow, window_meta
ModalWindow, window_meta = classes.make("ModalWindow", nil, function(number, title, text)
	return setmetatable({
		number = number, title = title, text = text, buttons = {}, choices = {}, enter = 255, escape = 255,
	}, window_meta)
end)
window_meta.has_objects = true

for method, field in pairs({
	Title = "title", Message = "text", DefaultEnterButton = "enter", DefaultEscapeButton = "escape",
}) do
	ModalWindow["get" .. method] = function(self)
		return self[field]
	end
	ModalWindow["set" .. method] = function(self, value)
		self[field] = value
		return true
	end
end

for method, field in pairs({ Button = "buttons", Choice = "choices" }) do
	ModalWindow["add" .. method] = function(self, number, text)
		table.insert(self[field], { number, text })
		return true
	end
	ModalWindow["get" .. method .. "Count"] = function(self)
		return #self[field]
	end
end

function ModalWindow:getId()
	return self.number
end

function ModalWindow:setPriority(value)
	self.priority = value == true
	return true
end

function ModalWindow:hasPriority()
	return self.priority == true
end

function ModalWindow:sendToPlayer(player)
	local list = {}
	for _, field in ipairs({ "buttons", "choices" }) do
		list[#list + 1] = char(#self[field])
		for _, it in ipairs(self[field]) do
			list[#list + 1] = text_of(it[2]) .. char(it[1])
		end
	end
	return send(player, 0xFA, little(self.number, 4), text_of(self.title), text_of(self.text), table.concat(list),
		char(self.escape, self.enter, self.priority and 1 or 0))
end

--------------------------------------------------------- moments of the client

-- Layouts read from the 15.40 client (`GAMEEVENT`). Each kind takes from
-- scripts only what it sends, in this order.
local events = {
	[GAME_EVENT_SIMPLE] = function(flag) return char(flag or 0) end,
	[GAME_EVENT_TITLE] = function(text) return text_of(text or "") end,
	[GAME_EVENT_BOSSTIARY] = function(id, flag) return little(id or 0, 2) .. char(flag or 0) end,
	[GAME_EVENT_QUEST] = function(name, completed) return text_of(name or "") .. char(completed and 1 or 0) end,
	[GAME_EVENT_COSMETIC] = function(id, name, flag)
		return little(id or 0, 2) .. text_of(name or "") .. char(flag or 0)
	end,
	[GAME_EVENT_PROFICIENCY] = function(id, name) return little(id or 0, 2) .. text_of(name or "") end,
	[GAME_EVENT_SPELL_UNLOCKED] = function(spell) return little(spell or 0, 4) end,
	[GAME_EVENT_LEADER_MONSTER_KILLED] = function(id, points) return little(id or 0, 2) .. little(points or 0, 4) end,
}
for _, kind in ipairs({
	GAME_EVENT_BOUNTY_TASK, GAME_EVENT_WEEKLY_TASK, GAME_EVENT_SUBAREA_UNLOCKED, GAME_EVENT_AREA_UNLOCKED,
}) do
	events[kind] = function(id) return little(id or 0, 2) end
end

function Player:sendGameEvent(kind, ...)
	local write = events[kind]
	return write ~= nil and send(self, 0x75, char(kind), write(...))
end

local simple = {
	[SCREENSHOT_TYPE_DEATHPVE] = 2, [SCREENSHOT_TYPE_DEATHPVP] = 3,
	[SCREENSHOT_TYPE_PLAYERKILLASSIST] = 4, [SCREENSHOT_TYPE_PLAYERKILL] = 5,
	[SCREENSHOT_TYPE_PLAYERATTACKING] = 6, [SCREENSHOT_TYPE_TREASUREFOUND] = 7, [SCREENSHOT_TYPE_GIFTOFLIFE] = 8,
}

function Player:takeScreenshot(kind, _, _, achievement, race, step)
	if kind == SCREENSHOT_TYPE_BOSSDEFEATED then
		-- The engine tells of every boss, not only of those behind a lever.
		return true
	elseif simple[kind] then
		return send(self, 0x75, char(1, simple[kind]))
	elseif kind == SCREENSHOT_TYPE_ACHIEVEMENT and achievement and achievement ~= "" then
		return send(self, 0x75, char(2), text_of(achievement))
	elseif kind == SCREENSHOT_TYPE_LEVELUP then
		return send(self, 0x75, char(4), little(math.min(self:getLevel(), 0xFFFF), 2))
	elseif kind == SCREENSHOT_TYPE_BESTIARYENTRYCOMPLETED or kind == SCREENSHOT_TYPE_BESTIARYENTRYUNLOCKED then
		return (race or 0) > 0 and send(self, 0x75, char(6), little(race, 2), char(step or 0))
	end
	return false
end

function Player:sendAmbientSoundEffect(sound)
	return send(self, 0x85, char(0), little(sound, 2))
end

function Player:sendMusicSoundEffect(sound)
	return send(self, 0x85, char(1), little(sound, 2))
end

function Position:sendDoubleSoundEffect(first, second)
	self:sendSingleSoundEffect(first)
	return self:sendSingleSoundEffect(second)
end

-- For one player alone, where it is.
function Player:sendSingleSoundEffect(sound)
	local at = self:getPosition()
	native.sound(at.x, at.y, at.z, sound, self)
	return true
end

Player.sendDoubleSoundEffect = Position.sendDoubleSoundEffect

function Player:sendBlessStatus()
	local count = 0
	for blessing = 2, 8 do
		count = count + (self:hasBlessing(blessing) and 1 or 0)
	end
	local color = count >= 7 and 3 or count >= 5 and 2 or 1
	return send(self, 0x9C, little(count >= 5 and self:getVocation():getId() > 0 and 1 or 0, 2), char(color))
end

----------------------------------------------------------- messages elsewhere

-- Canary posts these to an address of the web. Without one, they are written
-- in the log of the server.
local Webhook, hook_meta = classes.make("Webhook")
hook_meta.has_objects = true
function Webhook.sendMessage(title, text)
	native.log("info", "announcement: " .. tostring(title) .. (type(text) == "string" and " - " .. text or ""))
	return true
end

local metrics, metrics_meta = classes.make("metrics")
metrics_meta.has_objects = true
function metrics.addCounter() end

for _, run in ipairs({ Player.updateFood, metrics.addCounter }) do
	own(run)
end
