using Ktory.Unity;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;
#if ENABLE_INPUT_SYSTEM
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.UI;
#endif

// In the predefined assembly so the optional Input System reference is resolved only when installed.
public sealed class MinimalUIInput : MonoBehaviour
{
    public KtoryPlayer player;
    public Button continueButton;
    private GameObject createdEventSystem;
    private void OnEnable()
    {
        continueButton.onClick.AddListener(player.Advance);
        if (EventSystem.current != null) return;
        createdEventSystem = new GameObject("Ktory EventSystem", typeof(EventSystem));
#if ENABLE_INPUT_SYSTEM
        createdEventSystem.AddComponent<InputSystemUIInputModule>();
#elif ENABLE_LEGACY_INPUT_MANAGER
        createdEventSystem.AddComponent<StandaloneInputModule>();
#endif
    }
    private void OnDisable()
    {
        if (continueButton != null && player != null) continueButton.onClick.RemoveListener(player.Advance);
        if (createdEventSystem != null) Destroy(createdEventSystem);
    }
    private void Update()
    {
        bool advance = false;
#if ENABLE_INPUT_SYSTEM
        var keyboard = Keyboard.current;
        advance |= keyboard != null && (keyboard.spaceKey.wasPressedThisFrame || keyboard.enterKey.wasPressedThisFrame);
#endif
#if ENABLE_LEGACY_INPUT_MANAGER
        advance |= Input.GetKeyDown(KeyCode.Space) || Input.GetKeyDown(KeyCode.Return);
#endif
        if (advance) player.Advance();
    }
}
