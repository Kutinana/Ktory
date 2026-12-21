---
title: Quickstart
description: Get up and running with the Ktory core and your first script in 5 minutes
sidebar:
  order: 2
---

Without installing any software, you can immediately visit the <a href="https://reader.ktory.ink/" target="_blank" rel="noopener noreferrer">Ktory Online Reader</a> to read the bundled story *Phosphorescence* in Chinese, Japanese, or English, with background music and two character portraits. You can also use this platform to start writing your very first Ktory script right in the browser.

Below, this guide will quickly introduce how to bring Ktory into your own projects.

Write a short scene, then play it and choose a branch in the Reader.

## Writing Your First Script

Create a file named `prologue.ktr` on your computer and write the following content:

```ktory
Alice: You're awake? How do you feel?
  .expression(smile)

You blink, looking at the unfamiliar girl before you.

#choice
  * [Who are you...?]
    The girl shakes her head without answering.
  * [Look around first]
    You survey your surroundings; this seems to be an ancient stone tower.

Alice: Let's get out of here first.
```

Ktory is committed to making scriptwriting as intuitive as writing lines in a play:
- `Alice:` specifies the speaker, followed by their dialogue.
- `.expression(smile)`: This is a **decorator** attached to the dialogue. You can freely define custom decorators, or omit them entirely.
- Lines without a speaker are treated as **narration**.
- `#choice`: Opens a choice block. Options are listed with `*` and enclosed in brackets `[]`.
- Whichever option the player picks, the story naturally converges back to Alice's final line.

## Play the scene in the Reader

Open the online Reader. Upload your `.ktr` file or paste it into the source editor and select **Reload & preview**. Pick an option and check the first line of its branch.

The interface language at the top changes the controls and hints. **Story** starts on **Auto**, which follows each section’s settings. Choose a language under **Translation** to read a second version alongside the first. The browser remembers these preferences.

## Run the Reader locally

Run these commands at the repository root, then open `http://127.0.0.1:8000/`.

```sh
pnpm --dir src/Ktory.VSCode install --frozen-lockfile
node scripts/build-reader.mjs
python3 -m http.server 8000 --bind 127.0.0.1 --directory artifacts/reader/wwwroot
```

## Key Details to Keep in Mind

- **Beat**: A logical stopping point for dialogue or narration. Each time you press Enter or click the dialogue box, the core advances through one "beat".
- **The teleprompter doesn't care about typewriters**: The core is only responsible for telling the game engine "it's time to show this line now." Whether that line appears via a typewriter letter-by-letter animation, fades in, or plays alongside voice acting is entirely up to the game engine.
- **Selecting is advancing**: When calling `SubmitChoice()` to submit an option, the core already turns to the first line of the selected branch and pauses there. You do not need to—and should not—call `Step()` an extra time.
- **Session and presentation token (`PresentationToken`)**: Capture `player.CurrentPresentationToken` when displaying content and keep it with the input. It identifies both the session and the beat. Old callbacks and repeat delivery of a consumed submission are ignored with background diagnostics. An asynchronous callback must not read a new token when it finally runs.

## Next Steps

Now you have mastered Ktory's core interaction loop! From here, you can:

- Head over to [Script Syntax](/en/02-syntax/01-anchor-decorator/) to unlock loops, conditions, and custom decorators.
- Explore [Localization & Multilingual Support](/en/02-syntax/04-localization/) to experience the convenience of seamless hot-reloading across languages without duplicating script files.
- Check out the [Unity Integration Guide](/en/03-integration/01-unity-upm/) to connect the teleprompter into real game visuals and staging.
