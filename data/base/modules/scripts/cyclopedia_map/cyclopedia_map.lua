-- 0xDB CYLOPEDIAMAPACTION (recvbyte 219), official layout of 15.40 (client.exe 0x140687a10):
-- u8 action; 0 and 2: u16; 1: u16 + u32. The work is in data/libs/systems/cyclopedia_map.lua.
-- modules.xml needs: <module type="recvbyte" byte="219" script="cyclopedia_map/cyclopedia_map.lua"/>
if not CyclopediaMap then
	dofile(CORE_DIRECTORY .. "/libs/systems/cyclopedia_map.lua")
end

function onRecvbyte(player, msg, byte)
	if byte == CyclopediaMap.OPCODE_ACTION then
		CyclopediaMap.parseAction(player, msg)
	end
end
