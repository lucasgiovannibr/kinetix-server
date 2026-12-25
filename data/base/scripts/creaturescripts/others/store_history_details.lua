-- "Details" of a Store history row: since 15.40 they go through the official packets 0xC9 (asked by the client)
-- and 0xCB (answer), in data/libs/gamestore/parsers.lua (parseGetTransactionDetails) and senders.lua
-- (sendTransactionDetails). The old extended opcode 225 is no longer answered.
-- The event stays registered, doing nothing, only because data/scripts/creaturescripts/player/login.lua still calls
-- player:registerEvent("StoreHistoryDetails"); remove both together.
local storeHistoryDetails = CreatureEvent("StoreHistoryDetails")

function storeHistoryDetails.onExtendedOpcode(player, opcode, buffer)
	return true
end

storeHistoryDetails:register()
