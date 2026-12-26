local ffi = require("ffi")
ffi.cdef[[
char *canto_request_v1(const char *input);
void canto_free_v1(char *output);
]]
local lib = ffi.load(assert(os.getenv("CANTO_LIBRARY")))
return function(json)
    assert(not json:find("%z"), "embedded NUL")
    local p = lib.canto_request_v1(json)
    assert(p ~= nil, "invalid Canto input")
    local reply = ffi.string(p)
    lib.canto_free_v1(p)
    return reply
end
