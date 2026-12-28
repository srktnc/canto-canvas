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

_lib.canto_open_v2.argtypes = []
_lib.canto_open_v2.restype = c.c_uint64
_lib.canto_send_v2.argtypes = [c.c_uint64, c.c_char_p, c.c_size_t]
_lib.canto_send_v2.restype = c.c_void_p
_lib.canto_close_v2.argtypes = [c.c_uint64]
_lib.canto_close_v2.restype = c.c_bool

class Session:
    """Use with a context manager, on one thread."""
    def __init__(self):
        self.handle = _lib.canto_open_v2()
        if not self.handle:
            raise RuntimeError("cannot create Canto session")

    def send(self, command):
        raw = json.dumps(command, ensure_ascii=False, allow_nan=False).encode()
        ptr = _lib.canto_send_v2(self.handle, raw, len(raw))
        if not ptr:
            raise ValueError("invalid session, thread or request")
        try:
            return json.loads(c.string_at(ptr))
        finally:
            _lib.canto_free_v1(ptr)

    def close(self):
        if self.handle and not _lib.canto_close_v2(self.handle):
            raise RuntimeError("close on the creating thread")
        self.handle = 0

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
