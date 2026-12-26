"""Canto CPU rendering and layout bridge. Set CANTO_LIBRARY to the shared library."""
import ctypes as c
import json
import os

_lib = c.CDLL(os.environ["CANTO_LIBRARY"])
_lib.canto_request_v1.argtypes = [c.c_char_p]
_lib.canto_request_v1.restype = c.c_void_p
_lib.canto_free_v1.argtypes = [c.c_void_p]
_lib.canto_free_v1.restype = None

def request(data):
    ptr = _lib.canto_request_v1(json.dumps(data).encode())
    if not ptr:
        raise ValueError("invalid Canto request")
    try:
        return json.loads(c.string_at(ptr))
    finally:
        _lib.canto_free_v1(ptr)
