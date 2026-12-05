using System.Linq;
using Ktory.Unity;
using NUnit.Framework;
using UnityEditor.SceneManagement;

public sealed class ReaderSampleSceneTests
{
    [Test]
    public void GeneratedSceneHasCompleteReferences()
    {
        var scene = EditorSceneManager.GetSceneByPath(ReaderSampleBuilder.ScenePath);
        bool opened = !scene.isLoaded;
        if (opened) scene = EditorSceneManager.OpenScene(ReaderSampleBuilder.ScenePath, OpenSceneMode.Additive);
        try
        {
            var root = scene.GetRootGameObjects().Single(go => go.GetComponent<KtoryPlayer>() != null);
            ReaderSampleBuilder.Verify(root);
            StringAssert.StartsWith("// title: The Last Ferry", root.GetComponent<KtoryPlayer>().script.text);
        }
        finally { if (opened) EditorSceneManager.CloseScene(scene, true); }
    }
}

