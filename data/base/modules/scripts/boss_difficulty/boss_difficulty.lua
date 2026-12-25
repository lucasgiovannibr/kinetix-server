-- Boss Difficulty System: pacote 0xC2 do OTClient 15.40. A regra esta em libs/systems/boss_difficulty*.lua.
function onRecvbyte(player, msg, byte)
	if byte ~= BossDifficulty.CLIENT_PACKET or not BossDifficulty.isWindowClient(player) then
		return false
	end
	return BossDifficulty.handlePacket(player, msg)
end
