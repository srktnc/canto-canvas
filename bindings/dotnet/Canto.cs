using System;
using System.Runtime.InteropServices;
public static class Canto {
    [DllImport("canto_bridge", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr canto_request_v1([MarshalAs(UnmanagedType.LPUTF8Str)] string json);
    [DllImport("canto_bridge", CallingConvention = CallingConvention.Cdecl)]
    private static extern void canto_free_v1(IntPtr output);
    public static string Request(string json) {
        if (json.Contains('\0')) throw new ArgumentException("embedded NUL");
        var p = canto_request_v1(json);
        if (p == IntPtr.Zero) throw new ArgumentException("invalid Canto input");
        try { return Marshal.PtrToStringUTF8(p)!; }
        finally { canto_free_v1(p); }
    }
}
