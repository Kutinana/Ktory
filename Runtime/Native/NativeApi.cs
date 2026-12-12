using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Ktory.Core.Common;

[assembly: InternalsVisibleTo("Ktory.Unity")]
[assembly: InternalsVisibleTo("Ktory.Unity.Editor")]
[assembly: InternalsVisibleTo("Ktory.Unity.Editor.Tests")]

namespace Ktory.Core.Runtime
{
    internal enum TickPhase : uint { All, Displays, Session }

    internal static class NativeApi
    {
#if (UNITY_IOS || UNITY_WEBGL) && !UNITY_EDITOR
        private const string Library = "__Internal";
#else
        private const string Library = "ktory_ffi";
#endif
        [StructLayout(LayoutKind.Sequential)]
        private struct Buffer { internal IntPtr ptr; internal UIntPtr len; internal int code; }

        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_player_create(byte[] source, UIntPtr len);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_player_create_project(byte[] request, UIntPtr len);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_project_inspect(byte[] request, UIntPtr len);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_player_destroy(uint handle);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_player_invoke(uint handle, byte[] request, UIntPtr len);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_player_tick(uint handle, double delta, byte[] sources, UIntPtr len, TickPhase phase);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_player_debug_state(uint handle);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_lint_project(byte[] source, UIntPtr len, byte[] files, UIntPtr filesLen);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern Buffer ktory_parse(byte[] source, UIntPtr len);
        [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
        private static extern void ktory_buffer_free(Buffer buffer);

        private static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);
        private static UIntPtr Size(byte[] bytes) => new UIntPtr((uint)bytes.Length);
        private static string? Copy(Buffer buffer, bool syntax = false)
        {
            if (buffer.ptr == IntPtr.Zero && buffer.code == 0) return null;
            try
            {
                var bytes = new byte[checked((int)buffer.len.ToUInt64())];
                Marshal.Copy(buffer.ptr, bytes, 0, bytes.Length);
                var value = Utf8.GetString(bytes);
                if (buffer.code != 0)
                {
                    if (syntax && buffer.code == 1 && value.StartsWith("{", StringComparison.Ordinal))
                    {
                        var error = SnapshotJson.Read(value);
                        throw new KtoryException(error.Str("message"), error.Num("line"), error.Num("column"));
                    }
                    throw new KtoryException(value);
                }
                return value;
            }
            finally { ktory_buffer_free(buffer); }
        }

        internal static uint Create(string source)
        {
            var bytes = Utf8.GetBytes(source);
            return uint.Parse(Copy(ktory_player_create(bytes, Size(bytes)), syntax: true)!, System.Globalization.CultureInfo.InvariantCulture);
        }

        internal static uint CreateProject(string request)
        {
            var bytes = Utf8.GetBytes(request);
            return uint.Parse(Copy(ktory_player_create_project(bytes, Size(bytes)), syntax: true)!,
                System.Globalization.CultureInfo.InvariantCulture);
        }

        internal static SnapshotJson InspectProject(string request)
        {
            var bytes = Utf8.GetBytes(request);
            return SnapshotJson.Read(Copy(ktory_project_inspect(bytes, Size(bytes)))!);
        }

        internal static void Destroy(uint handle)
        {
            var result = ktory_player_destroy(handle);
            if (result.ptr != IntPtr.Zero) ktory_buffer_free(result);
        }

        internal static SnapshotJson Invoke(uint handle, string json)
        {
            var bytes = Utf8.GetBytes(json);
            return SnapshotJson.Read(Copy(ktory_player_invoke(handle, bytes, Size(bytes)))!);
        }
        internal static SnapshotJson? Tick(uint handle, double delta, string? samples, TickPhase phase)
        {
            var bytes = samples == null ? Array.Empty<byte>() : Utf8.GetBytes(samples);
            var json = Copy(ktory_player_tick(handle, delta, bytes, Size(bytes), phase));
            return json == null ? null : SnapshotJson.Read(json);
        }
        internal static SnapshotJson DebugState(uint handle) => SnapshotJson.Read(Copy(ktory_player_debug_state(handle))!);
        internal static SnapshotJson Parse(string source)
        {
            var bytes = Utf8.GetBytes(source);
            return SnapshotJson.Read(Copy(ktory_parse(bytes, Size(bytes)), syntax: true)!);
        }
        internal static SnapshotJson LintProject(string source, string declarations)
        {
            var bytes = Utf8.GetBytes(source);
            var files = Utf8.GetBytes(declarations);
            return SnapshotJson.Read(Copy(ktory_lint_project(bytes, Size(bytes), files, Size(files)))!);
        }
    }
}
