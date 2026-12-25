-- 0x81 FRIENDSYSTEMACTION (recvbyte 129) of the Social dialog; the system lives in data/libs/systems/friends.lua.
-- Registered in data/modules/modules.xml: <module type="recvbyte" byte="129" script="friends/friends.lua"/>
function onRecvbyte(player, msg, byte)
	if byte ~= FriendSystem.CLIENT_OPCODE then
		return false
	end
	FriendSystem.parseAction(player, msg)
	return true
end
