-- Create, use and explicitly close the session on the same OS thread.
local ffi = require("ffi")
ffi.cdef[[
uint64_t canto_open_v2(void);
char *canto_send_v2(uint64_t id, const uint8_t *input, size_t len);
bool canto_close_v2(uint64_t id);
void canto_free_v1(char *output);
]]
local lib = ffi.load(assert(os.getenv("CANTO_LIBRARY")))
return function()
    local handle = lib.canto_open_v2()
    assert(handle ~= 0, "cannot create Canto session")
    local session = {}
    function session:send(json)
        assert(handle ~= nil and type(json) == "string", "expected a live session and JSON")
        local ptr = lib.canto_send_v2(handle, json, #json)
        assert(ptr ~= nil, "invalid Canto thread or input")
        local result = ffi.string(ptr)
        lib.canto_free_v1(ptr)
        return result
    end
    function session:close()
        if handle ~= nil then
            assert(lib.canto_close_v2(handle), "close on the creating thread")
            handle = nil
        end
    end
    return session
end
