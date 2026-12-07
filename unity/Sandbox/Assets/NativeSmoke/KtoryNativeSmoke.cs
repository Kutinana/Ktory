#if UNITY_EDITOR || KTORY_NATIVE_SMOKE
using System;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine;

public sealed class KtoryNativeSmoke : MonoBehaviour
{
#if (UNITY_IOS || UNITY_WEBGL) && !UNITY_EDITOR
    private const string Library = "__Internal";
#else
    private const string Library = "ktory_ffi";
#endif

    [StructLayout(LayoutKind.Sequential)]
    private struct Buffer
    {
        public IntPtr ptr;
        public UIntPtr len;
        public int code;
    }

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    private static extern Buffer ktory_version();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    private static extern Buffer ktory_lint([In] byte[] source, UIntPtr len);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    private static extern void ktory_buffer_free(Buffer buffer);

    private static string Copy(Buffer result)
    {
        try
        {
            var bytes = new byte[checked((int)result.len.ToUInt64())];
            if (bytes.Length != 0) Marshal.Copy(result.ptr, bytes, 0, bytes.Length);
            var text = new UTF8Encoding(false, true).GetString(bytes);
            if (result.code != 0) throw new InvalidOperationException(text);
            return text;
        }
        finally
        {
            ktory_buffer_free(result);
        }
    }

    private static string Lint(string script)
    {
        var bytes = Encoding.UTF8.GetBytes(script);
        return Copy(ktory_lint(bytes, new UIntPtr((uint)bytes.Length)));
    }

    [Serializable]
    private class Diagnostic
    {
        public int line = 0;
        public int severity = 0;
        public string code = "";
        public string message = "";
    }

    [Serializable]
    private class Report { public Diagnostic[] diagnostics = Array.Empty<Diagnostic>(); }

    public static void Check()
    {
        string version = Copy(ktory_version());
        string clean = Lint(": 海");
        string lint = Lint(": 海\n-> Missing港");
        Debug.Log($"Ktory Rust {version} lint={lint}");
        var result = JsonUtility.FromJson<Report>("{\"diagnostics\":" + lint + "}").diagnostics;
        if (!Version.TryParse(version, out _) || clean != "[]" || result.Length != 1 ||
            result[0].line != 2 || result[0].severity != 1 || result[0].code != "KTR_E004" ||
            !result[0].message.Contains("Missing港"))
            throw new InvalidOperationException("Unexpected Ktory native version or diagnostics.");
        var host = new GameObject("Ktory runtime check");
        try
        {
            var player = host.AddComponent<Ktory.Unity.KtoryPlayer>();
            player.playOnStart = false;
            player.manualTick = true;
            player.Play(new TextAsset("@defaultLang: zh\n: 海\n  @en: Sea\n: 港"));
            var seq = player.CurrentSequencer;
            if (seq?.CurrentPayload?.Content != "海") throw new InvalidOperationException("Missing first beat.");
            var saved = player.SaveSnapshot();
            player.SetLanguages("en", "zh");
            if (seq.CurrentPayload?.Content != "Sea") throw new InvalidOperationException("Language refresh failed.");
            player.Tick(0.25f);
            player.Advance();
            if (seq.CurrentPayload?.Content != "港") throw new InvalidOperationException("Advance failed.");
            if (player.LoadSnapshot(saved) || player.CurrentSequencer?.CurrentPayload?.Content != "Sea")
                throw new InvalidOperationException("Snapshot round trip failed.");
            player.Stop();
        }
        finally
        {
            if (Application.isPlaying) Destroy(host);
            else DestroyImmediate(host);
        }
        Debug.Log($"KTORY_NATIVE_SMOKE_OK {Application.platform} Unity {Application.unityVersion}");
    }

    private void Start() => Check();
}
#endif
