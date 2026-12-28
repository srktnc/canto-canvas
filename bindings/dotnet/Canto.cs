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

    [DllImport("canto_bridge", CallingConvention = CallingConvention.Cdecl)]
    private static extern ulong canto_open_v2();
    [DllImport("canto_bridge", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr canto_send_v2(ulong handle, byte[] data, nuint length);
    [DllImport("canto_bridge", CallingConvention = CallingConvention.Cdecl)]
    [return: MarshalAs(UnmanagedType.I1)]
    private static extern bool canto_close_v2(ulong handle);

    public sealed class Session : IDisposable {
        private ulong handle;
        public Session() {
            handle = canto_open_v2();
            if (handle == 0) throw new InvalidOperationException("cannot create Canto session");
        }
        public string Send(string json) {
            if (handle == 0) throw new ObjectDisposedException(nameof(Session));
            var data = System.Text.Encoding.UTF8.GetBytes(json);
            var p = canto_send_v2(handle, data, (nuint)data.Length);
            if (p == IntPtr.Zero) throw new InvalidOperationException("invalid session, thread or request");
            try { return Marshal.PtrToStringUTF8(p)!; }
            finally { canto_free_v1(p); }
        }
        public void Dispose() {
            if (handle != 0 && !canto_close_v2(handle))
                throw new InvalidOperationException("close on the creating thread");
            handle = 0;
        }
    }
}
