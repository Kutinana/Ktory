using System;
using System.IO;
using UnityEditor;
using UnityEditor.Build.Reporting;
using UnityEditor.SceneManagement;
using UnityEngine;

public static class KtoryNativeSmokeBuild
{
    [MenuItem("Tools/Ktory/Run Rust Native Smoke")]
    public static void CheckEditor() => KtoryNativeSmoke.Check();

    public static void Build()
    {
        var target = EditorUserBuildSettings.activeBuildTarget;
        var output = Environment.GetEnvironmentVariable("KTORY_SMOKE_OUTPUT");
        if (string.IsNullOrEmpty(output)) throw new ArgumentException("Set KTORY_SMOKE_OUTPUT.");
        var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
        new GameObject("Rust FFI Smoke").AddComponent<KtoryNativeSmoke>();
        const string scenePath = "Assets/NativeSmoke/NativeSmoke.generated.unity";
        if (!EditorSceneManager.SaveScene(scene, scenePath)) throw new IOException(scenePath);
        if (target == BuildTarget.WebGL)
            PlayerSettings.WebGL.compressionFormat = WebGLCompressionFormat.Disabled;
        var report = BuildPipeline.BuildPlayer(new BuildPlayerOptions {
            scenes = new[] { scenePath }, target = target, locationPathName = output,
            extraScriptingDefines = new[] { "KTORY_NATIVE_SMOKE" },
            options = BuildOptions.Development,
        });
        if (report.summary.result != BuildResult.Succeeded)
            throw new InvalidOperationException($"{target} build: {report.summary.result}");
    }
}
