-- Character Auction, for testing and support:
--   /auction process       runs the auction cycle now (the same that runs at startup and at the server save)
--   /auction cancel <id>   cancels an auction that has no bid (the fee is given back only before it starts)
local characterAuction = TalkAction("/auction")

function characterAuction.onSay(player, words, param)
	logCommand(player, words, param)

	local split = param:split(",")
	if #split == 1 then
		split = param:split(" ")
	end
	local action = (split[1] or ""):trim():lower()

	if action == "process" then
		local result = Game.processCharacterAuctions()
		if not result then
			player:sendTextMessage(MESSAGE_ADMINISTRATOR, "The Character Auction is disabled.")
			return true
		end
		player:sendTextMessage(MESSAGE_ADMINISTRATOR, string.format("Character Auction cycle: %d started, %d ended without bid, %d sold, %d awaiting payment, %d annulled, %d failed.", result.started, result.closedWithoutBid, result.sold, result.awaitingPayment, result.annulled, result.failed))
		return true
	end

	if action == "cancel" then
		local auctionId = tonumber((split[2] or ""):trim())
		if not auctionId or auctionId < 1 or auctionId ~= math.floor(auctionId) then
			player:sendTextMessage(MESSAGE_ADMINISTRATOR, "Usage: /auction cancel <auction id>")
			return true
		end

		local cancelled, detail = Game.cancelCharacterAuction(auctionId)
		if cancelled then
			player:sendTextMessage(MESSAGE_ADMINISTRATOR, string.format("Auction %d cancelled, the fee was %s.", auctionId, detail and "given back" or "kept"))
		else
			player:sendTextMessage(MESSAGE_ADMINISTRATOR, tostring(detail))
		end
		return true
	end

	player:sendTextMessage(MESSAGE_ADMINISTRATOR, "Usage: /auction process | /auction cancel <auction id>")
	return true
end

characterAuction:separator(" ")
characterAuction:groupType("god")
characterAuction:register()
