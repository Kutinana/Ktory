using System;
using System.Linq;
using UnityEditor.PackageManager;
using UnityEngine;

namespace Ktory.Unity.Editor
{
    // Both UI samples compile against these assemblies. Do not introduce a
    // dependency on them in the editor, player or standalone debugging probe.
    internal readonly struct WelcomeRequirements
    {
        internal readonly bool UI, TMP, Audio, Essentials;
        internal bool CanCompileUI => UI && TMP && Audio;
        internal const string AudioPackage = "com.unity.modules.audio";

        internal WelcomeRequirements(bool ui, bool tmp, bool audio, bool essentials)
        {
            UI = ui;
            TMP = tmp;
            Audio = audio;
            Essentials = essentials;
        }

        internal static WelcomeRequirements Inspect()
        {
            var settings = Type.GetType("TMPro.TMP_Settings, Unity.TextMeshPro");
            return new WelcomeRequirements(
                Type.GetType("UnityEngine.UI.Button, UnityEngine.UI") != null,
                Type.GetType("TMPro.TMP_Text, Unity.TextMeshPro") != null,
                // The editor itself loads AudioSource even if the module is disabled in this project.
                PackageInfo.GetAllRegisteredPackages().Any(package => package.name == AudioPackage),
                settings != null && Resources.Load("TMP Settings", settings) != null);
        }
    }
}
