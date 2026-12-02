using System;
using System.IO;
using System.Linq;
using Ktory.Unity;
using Ktory.Unity.MinimalUI;
using TMPro;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;

public static class ReaderSampleBuilder
{
    public const string Generated = "Assets/ReaderSample/Generated";
    public const string ScenePath = Generated + "/ReaderSample.unity";

    public static void Build() => BuildAndVerify(false);

    public static void BuildForTests() => BuildAndVerify(true);

    public static void OpenSample() => EditorSceneManager.OpenScene(ScenePath, OpenSceneMode.Single);

    private static void BuildAndVerify(bool forTests)
    {
        try
        {
            BuildScene();
            // Existing package DebuggingTests enter Play Mode from Edit Mode and expect
            // an empty registry. Never auto-start the demo alongside those test hosts.
            if (forTests)
            {
                var boot = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
                if (!EditorSceneManager.SaveScene(boot, Generated + "/ReaderTestsBoot.unity"))
                    throw new InvalidOperationException("Cannot save the empty test bootstrap scene.");
            }
            Debug.Log("Ktory ReaderSample generated and verified.");
        }
        catch (Exception exception)
        {
            Debug.LogException(exception);
            EditorApplication.Exit(1);
        }
    }

    private static T Load<T>(string path) where T : UnityEngine.Object
    {
        var asset = AssetDatabase.LoadAssetAtPath<T>(path);
        if (asset == null) throw new InvalidOperationException($"Missing {typeof(T).Name} at {path}");
        return asset;
    }

    private static void ImportTmpResources()
    {
        // TMP Essential Resources are committed under Assets/TextMesh Pro (Unity cannot import them reliably in batch mode).
        if (Resources.Load<TMP_Settings>("TMP Settings") == null)
            throw new InvalidOperationException("TMP Essential Resources are missing; restore Assets/TextMesh Pro from the repository.");
    }

    private static TMP_FontAsset MakeFont(string path, string output)
    {
        var existing = AssetDatabase.LoadAssetAtPath<TMP_FontAsset>(output);
        if (existing != null) return existing;
        var font = AssetDatabase.LoadAssetAtPath<Font>(path);
        if (font == null) return null;
        var asset = TMP_FontAsset.CreateFontAsset(font);
        if (asset == null) return null;
        AssetDatabase.CreateAsset(asset, output);
        asset.material.name = "Font Material";
        AssetDatabase.AddObjectToAsset(asset.material, asset);
        foreach (var texture in asset.atlasTextures)
        {
            texture.name = "Font Atlas";
            AssetDatabase.AddObjectToAsset(texture, asset);
        }
        return asset;
    }

    private static void BuildScene()
    {
        ImportTmpResources();
        foreach (string id in new[] { "kutori", "william" })
        {
            string path = $"Assets/ReaderSample/Portraits/{id}.png";
            var importer = (TextureImporter)AssetImporter.GetAtPath(path);
            if (importer.textureType != TextureImporterType.Sprite)
            {
                importer.textureType = TextureImporterType.Sprite;
                importer.spriteImportMode = SpriteImportMode.Single;
                importer.SaveAndReimport();
            }
        }
        var portraits = ScriptableObject.CreateInstance<KtoryPortraitSet>();
        foreach (string id in new[] { "kutori", "william" })
            portraits.entries.Add(new KtoryPortraitSet.Entry { id = id, sprite = Load<Sprite>($"Assets/ReaderSample/Portraits/{id}.png") });
        var audio = ScriptableObject.CreateInstance<KtoryAudioSet>();
        audio.entries.Add(new KtoryAudioSet.Entry { id = "Scarborough Fair.mp3", clip = Load<AudioClip>(Generated + "/Scarborough Fair.mp3") });
        // Replace only generated bindings; the original media and package sample remain untouched.
        AssetDatabase.DeleteAsset(Generated + "/Portraits.asset");
        AssetDatabase.DeleteAsset(Generated + "/Audio.asset");
        AssetDatabase.CreateAsset(portraits, Generated + "/Portraits.asset");
        AssetDatabase.CreateAsset(audio, Generated + "/Audio.asset");

        var package = UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(KtoryPlayer).Assembly);
        string prefabPath = $"Assets/Samples/{package.displayName}/{package.version}/Minimal UI/MinimalUI.prefab";
        var prefab = Load<GameObject>(prefabPath);
        var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
        var root = (GameObject)PrefabUtility.InstantiatePrefab(prefab, scene);
        var player = root.GetComponent<KtoryPlayer>();
        player.script = Load<TextAsset>(Generated + "/sample.ktr");
        player.primaryLanguage = "";
        player.secondaryLanguage = "en";
        player.playOnStart = true;
        var portrait = root.GetComponent<PortraitTagHandler>();
        portrait.portraits = portraits;
        root.GetComponent<BgmTagHandler>().audioSet = audio;

        // Optional local open-font copies provided by the bootstrap script (not redistributed).
        // CJK coverage is a renderer concern; use a suitable font in your own project.
        var jp = MakeFont(Generated + "/Japanese.otf", Generated + "/Japanese.asset");
        var zh = MakeFont(Generated + "/Chinese.otf", Generated + "/Chinese.asset");
        if (jp != null)
        {
            if (jp.fallbackFontAssetTable == null) jp.fallbackFontAssetTable = new System.Collections.Generic.List<TMP_FontAsset>();
            if (zh != null && !jp.fallbackFontAssetTable.Contains(zh)) jp.fallbackFontAssetTable.Add(zh);
            EditorUtility.SetDirty(jp);
            foreach (var text in root.GetComponentsInChildren<TMP_Text>(true))
            {
                text.font = jp;
                PrefabUtility.RecordPrefabInstancePropertyModifications(text);
            }
        }
        else Debug.LogWarning("No local CJK font found; assign a CJK-capable TMP font asset to the ReaderSample texts.");

        foreach (var component in new Component[] { player, portrait, root.GetComponent<BgmTagHandler>() })
            PrefabUtility.RecordPrefabInstancePropertyModifications(component);
        new GameObject("Audio Listener").AddComponent<AudioListener>();
        if (!EditorSceneManager.SaveScene(scene, ScenePath))
            throw new InvalidOperationException("Cannot save ReaderSample scene.");
        EditorBuildSettings.scenes = new[] { new EditorBuildSettingsScene(ScenePath, true) };
        AssetDatabase.SaveAssets();
        Verify(root);
    }

    public static void Verify(GameObject root)
    {
        foreach (var tr in root.GetComponentsInChildren<Transform>(true))
            if (GameObjectUtility.GetMonoBehavioursWithMissingScriptCount(tr.gameObject) != 0)
                throw new InvalidOperationException("Missing script on " + tr.name);
        var player = root.GetComponent<KtoryPlayer>();
        var portrait = root.GetComponent<PortraitTagHandler>();
        var bgm = root.GetComponent<BgmTagHandler>();
        var clock = root.GetComponent<AudioSourceClockSource>();
        var choices = player.choicePresenter as ButtonChoicePresenter;
        if (player.script == null || player.mainLinePresenter == null || choices == null ||
            choices.container == null || choices.buttonTemplate == null ||
            player.trackPresenters.Count != 1 || player.trackPresenters.Any(r => r.presenter == null) ||
            player.tagHandlers.Length < 2 || player.clockSources.Length != 1 ||
            player.tagHandlers.Any(h => h == null) || player.clockSources.Any(c => c == null) ||
            portrait.portraits == null || portrait.left == null || portrait.right == null ||
            portrait.portraits.Find("kutori") == null || portrait.portraits.Find("william") == null ||
            portrait.portraits.entries.Any(e => e.sprite == null) ||
            bgm.source == null || bgm.audioSet == null || bgm.audioSet.Find("Scarborough Fair.mp3") == null || bgm.audioSet.entries.Any(e => e.clip == null) ||
            clock.source != bgm.source)
            throw new InvalidOperationException("Incomplete ReaderSample bindings.");
        var main = player.mainLinePresenter as TmpLinePresenter;
        if (main == null || main.speaker == null) throw new InvalidOperationException("Missing Main speaker.");
        var input = root.GetComponents<MonoBehaviour>().SingleOrDefault(c => c != null && c.GetType().Name == "MinimalUIInput");
        if (input == null) throw new InvalidOperationException("Missing input adapter.");
        var binding = new SerializedObject(input);
        if (binding.FindProperty("player").objectReferenceValue != player ||
            binding.FindProperty("continueButton").objectReferenceValue == null)
            throw new InvalidOperationException("Incomplete Continue button binding.");
        foreach (var presenter in root.GetComponentsInChildren<TmpLinePresenter>(true))
            if (presenter.body == null || presenter.secondary == null || presenter.group == null)
                throw new InvalidOperationException("Incomplete line presenter: " + presenter.name);
        foreach (var text in root.GetComponentsInChildren<TMP_Text>(true))
            if (text.font == null) throw new InvalidOperationException("Missing TMP font: " + text.name);
    }
}

