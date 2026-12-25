-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Parties as Canary's scripts know them. An object holds only the number of
-- the party, which is never used again.
local kinetix, parts = ...
local native = kinetix.native
local classes = parts.classes

local meta = classes.metas.Party
meta.has_objects = true
meta.__eq = function(one, other)
	return one.number == other.number
end

local function party(number)
	return number and setmetatable({ number = number }, meta) or nil
end

local function people(self)
	return classes.all(native.party_people(self.number) or {})
end

function Player:getParty()
	return party(native.party_of(self))
end

function Party:getLeader()
	return people(self)[1]
end

function Party:getMembers()
	local members = people(self)
	table.remove(members, 1)
	return members
end

function Party:getMemberCount()
	return #self:getMembers()
end

function Party:getInvitees()
	return classes.all(native.party_invited(self.number) or {})
end

function Party:getInviteeCount()
	return #self:getInvitees()
end

function Party:getUniqueVocationsCount()
	local seen, count = {}, 0
	for _, player in ipairs(people(self)) do
		local id = player:getVocation():getBaseId()
		if not seen[id] then
			seen[id], count = true, count + 1
		end
	end
	return count
end

function Party:addInvite(player)
	return native.party_invite(self:getLeader(), player)
end

function Party:removeInvite(player)
	native.party_revoke(self:getLeader(), player)
	return true
end

function Party:addMember(player)
	local leader = self:getLeader()
	native.party_invite(leader, player)
	return native.party_join(player, leader)
end

function Party:removeMember(player)
	if native.party_of(player) ~= self.number then
		return false
	end
	native.party_leave(player)
	return true
end

function Party:setLeader(player)
	native.party_lead(self:getLeader(), player)
	return self:getLeader() == player
end

function Party:disband()
	native.party_disband(self.number)
	return true
end

function Party:isSharedExperienceActive()
	return (native.party_shares(self.number))
end

function Party:isSharedExperienceEnabled()
	local _, works = native.party_shares(self.number)
	return works
end

function Party:setSharedExperience(active)
	native.party_share(self.number, active and true or false)
	return true
end

function Party:shareExperience(amount)
	native.party_teach(self.number, math.max(0, math.floor(amount)))
	return true
end

-- What two of the world changes give to every party while their reward lasts.
-- Their scripts keep it in their own tables, so they are asked now and then.
local function favor()
	local percent = 0
	local colours, light = rawget(_G, "ColoursOfMagic"), rawget(_G, "Lightbearer")
	if colours and colours.isWinner and colours.isWinner("orange") then
		percent = percent + colours.config.partyBonus * 100
	end
	if light and light.quest and light.quest.reward then
		percent = percent + light.config.partyBonus * 100
	end
	native.party_favor(math.floor(percent + 0.5))
end

kinetix.every(60 * 1000, favor, favor)
