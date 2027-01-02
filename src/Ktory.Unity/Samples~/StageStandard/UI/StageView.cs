using System;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.UI;
using Object = UnityEngine.Object;

namespace Ktory.Unity.Stage
{
    internal sealed class StageView
    {
        private static readonly string[] Sides = { "left", "center", "right" };
        private static readonly float[] Centers = { .22f, .5f, .78f };
        private readonly StageStandard stage;
        private readonly StageResolver assets;
        private readonly RectTransform camera, backdrop, portraits, illustration;
        private readonly Image tint, lower, curtain, upper, flash;
        private readonly CanvasGroup ui;
        private readonly System.Random random = new System.Random();
        private readonly Dictionary<string, Animation> animations = new Dictionary<string, Animation>();
        private readonly List<Animation> ticking = new List<Animation>();
        private readonly Actor[] cast = { new Actor(), new Actor(), new Actor() };
        private RawImage bg, cg;
        private StageCue pan;
        private bool instant;
        internal float Pan { get; private set; }
        private Vector3 zoom = new Vector3(1, .5f, .5f);
        private Vector2 shake;

        private sealed class Actor
        {
            internal RawImage image;
            internal StageCue item;
            internal Vector2 motion;
            internal Vector3 pose;
            internal float alpha, light;
            internal bool entering;
        }

        private sealed class Animation
        {
            internal string key;
            internal Action<float> paint;
            internal float elapsed, seconds;
        }

        internal StageView(StageStandard stage, StageResolver assets, RectTransform root, CanvasGroup ui)
        {
            this.stage = stage;
            this.assets = assets;
            this.ui = ui;
            StageStandard.Surface(root, "Base", new Color32(14, 13, 12, 255));
            camera = StageStandard.Fill(root, "Camera");
            backdrop = StageStandard.Fill(camera, "Background");
            portraits = StageStandard.Fill(camera, "Portraits");
            illustration = StageStandard.Fill(camera, "CG");
            tint = StageStandard.Surface(camera, "Tint", Color.clear);
            lower = StageStandard.Surface(root, "Mask", Color.clear);
            curtain = StageStandard.Surface(root, "Curtain", Color.clear);
            ui.transform.SetAsLastSibling();
            upper = StageStandard.Surface(root, "CoverUI", Color.clear);
            flash = StageStandard.Surface(root, "Flash", Color.clear);
        }

        private void Complete(string key)
        {
            if (!animations.TryGetValue(key, out var animation)) return;
            animations.Remove(key);
            animation.paint(1);
        }

        private void Animate(string key, float seconds, Action<float> paint)
        {
            animations.Remove(key);
            if (instant || stage.reduceMotion || seconds <= 0) { paint(1); return; }
            animations[key] = new Animation { key = key, paint = paint, seconds = seconds };
            paint(0);
        }

        internal void Tick(float dt)
        {
            if (animations.Count == 0) return;
            ticking.Clear();
            ticking.AddRange(animations.Values);
            foreach (var a in ticking)
            {
                if (!animations.TryGetValue(a.key, out var current) || current != a) continue;
                a.elapsed += dt;
                if (a.elapsed >= a.seconds) Complete(a.key);
                else a.paint(a.elapsed / a.seconds);
            }
            ticking.Clear();
        }

        internal void Finish()
        {
            Complete("cut");
            foreach (var key in new List<string>(animations.Keys)) if (key != "pan") Complete(key);
        }

        internal void Clear()
        {
            Finish();
            animations.Clear();
            foreach (var layer in new[] { tint, lower, curtain, upper, flash }) if (layer != null) layer.color = Color.clear;
            Remove(bg); Remove(cg);
            bg = cg = null;
            pan = null;
            Pan = 0;
            foreach (var actor in cast)
            {
                Remove(actor.image);
                actor.image = null;
                actor.item = null;
                actor.motion = Vector2.zero;
            }
            if (ui != null) { PaintUi(1, 1, Vector2.zero); ui.blocksRaycasts = true; }
            if (camera != null) Camera(new Vector3(1, .5f, .5f), Vector2.zero);
        }

        private void Camera(Vector3 factor, Vector2 offset)
        {
            zoom = factor; shake = offset;
            camera.pivot = new Vector2(zoom.y, 1 - zoom.z);
            camera.anchoredPosition = shake * stage.Height;
            camera.localScale = new Vector3(zoom.x, zoom.x, 1);
        }

        private void Overlay(string key, Image layer, StageCue effect)
        {
            var start = layer.color.a > 0 ? layer.color : effect.Paint(0);
            var goal = effect.Paint(effect.opacity);
            Animate(key, effect.seconds, t => layer.color = Color.Lerp(start, goal, t));
        }

        internal void Apply(StageFrame frame, bool restore = false, float progress = 0)
        {
            if (frame.kind == "line" || frame.kind == "directive" || frame.kind == "choice") Complete("cut");
            instant = restore;
            var state = frame.state;
            bool changeBg = restore || frame.Has("bg") || frame.Has("bgclear");
            bool changeCg = restore || frame.Has("cg") || frame.Has("cgclear");
            if (restore || frame.Has("tint")) Overlay("tint", tint, state.tint);
            if (restore || frame.Has("fadeout") || frame.Has("fadein"))
            {
                (state.mask.coverUI ? lower : upper).color = Color.clear;
                Overlay("mask", state.mask.coverUI ? upper : lower, state.mask);
            }
            if (restore || frame.Has("camerazoom"))
            {
                var start = zoom;
                var target = new Vector3(state.camera.scale, state.camera.x, state.camera.y) * .01f;
                Animate("camera", state.camera.seconds, t => Camera(Vector3.Lerp(start, target, Mathf.SmoothStep(0, 1, t)), shake));
            }
            if (restore || frame.kind == "choice" || frame.Has("hideui") || frame.Has("showui"))
                Interface(state, frame.AnimationFor("ui"));
            StageCue cut = null;
            if (changeBg && IsCurtain(state.bg)) cut = state.bg;
            if (changeCg && IsCurtain(state.cg) && (cut == null || cut.seconds < state.cg.seconds)) cut = state.cg;
            if (changeBg || changeCg) Complete("cut");
            if (cut != null && !restore && !stage.reduceMotion)
            {
                bool swapped = false;
                Animate("cut", cut.seconds, t =>
                {
                    Color color = cut.transition == "black" ? Color.black : Color.white;
                    color.a = 1 - Mathf.Abs(2 * t - 1);
                    curtain.color = color;
                    if (!swapped && t >= .5f)
                    {
                        swapped = true;
                        Scene(frame, changeBg, changeCg, true);
                    }
                });
            }
            else if (!animations.ContainsKey("cut")) Scene(frame, changeBg, changeCg, restore, progress);
            if (!stage.reduceMotion && !restore) foreach (var shot in frame.shots) Shot(shot);
            instant = false;
        }

        private static bool IsCurtain(StageCue cue) => cue.transition == "black" || cue.transition == "white";

        private Vector2 Pixels(Vector2 offset) => new Vector2(offset.x * stage.Aspect, offset.y) * stage.Height;

        private void PaintUi(float alpha, float scale, Vector2 offset)
        {
            ui.alpha = alpha;
            ui.transform.localScale = new Vector3(scale, scale, 1);
            ((RectTransform)ui.transform).anchoredPosition = Pixels(offset);
        }

        private void Interface(StageState state, StageAnimation preset)
        {
            ui.blocksRaycasts = !state.hidden;
            float start = ui.alpha;
            // Snapshots made before animation presets do not contain either endpoint.
            float scale = state.uiScale > 0 ? state.uiScale : 1;
            float goal = state.hidden ? 0 : state.uiScale > 0 ? state.uiOpacity : 1;
            Animate("ui", preset?.seconds ?? state.uiSeconds, t =>
            {
                if (t >= 1) PaintUi(goal, scale, Vector2.zero);
                else if (preset == null) PaintUi(Mathf.Lerp(start, goal, t), scale, Vector2.zero);
                else
                {
                    var sample = preset.Evaluate(t);
                    PaintUi(sample.Opacity * (preset.entering ? 1 : start), scale * sample.Scale, sample.Offset);
                }
            });
        }

        private void Scene(StageFrame frame, bool changeBg, bool changeCg, bool immediate, float progress = 0)
        {
            var state = frame.state;
            if (changeBg)
            {
                animations.Remove("pan");
                Pan = progress;
                bg = Picture("bg", backdrop, bg, state.bg, immediate);
            }
            if (changeCg) cg = Picture("cg", illustration, cg, state.cg, immediate);
            var next = state.pan;
            if (changeBg || frame.Has("bgpan"))
            {
                bool restart = changeBg || pan == null || next == null || pan.direction != next.direction || pan.seconds != next.seconds;
                if (restart || next == null || next.stopped || pan.stopped)
                {
                    animations.Remove("pan");
                    if (restart) Pan = progress;
                    pan = next;
                    if (bg != null) Cover(bg, pan, Pan, "", 1);
                    if (pan != null && !pan.stopped && !string.IsNullOrEmpty(pan.direction) && !stage.reduceMotion && bg != null)
                    {
                        float start = Pan;
                        bool wasInstant = instant;
                        instant = false;
                        Animate("pan", pan.seconds * (1 - start), t =>
                        {
                            Pan = Mathf.Lerp(start, 1, t);
                            if (!animations.ContainsKey("bg")) Cover(bg, pan, Pan, "", 1);
                        });
                        instant = wasInstant;
                    }
                }
            }
            for (int i = 0; i < cast.Length; i++)
                Portrait(i, state.portraits.At(i), state.speakerSide, immediate, frame.exitSeconds[i], frame.AnimationFor(Sides[i]));
        }

        private static void Remove(RawImage image)
        {
            if (image == null) return;
            image.gameObject.SetActive(false);
            Object.Destroy(image.gameObject);
        }

        private RawImage Art(Transform parent, string kind, StageCue item)
        {
            if (item == null || item.Empty) return null;
            var image = StageStandard.Fill(parent, item.id).gameObject.AddComponent<RawImage>();
            image.raycastTarget = false;
            image.texture = assets.Load<Texture2D>(kind, item);
            if (image.texture == null)
            {
                var label = stage.Label(image.transform, "Missing", 28, item.id);
                label.alignment = TMPro.TextAlignmentOptions.Center;
                label.richText = false;
                if (kind == "portrait") label.rectTransform.anchorMin = new Vector2(0, .55f);
            }
            return image;
        }

        private static void Paint(RawImage image, float alpha, float brightness = 1)
        {
            if (image == null) return;
            image.color = image.texture == null ? new Color(.23f, .27f, .36f, .78f * alpha)
                : new Color(brightness, brightness, brightness, alpha);
            if (image.texture == null) image.GetComponentInChildren<TMPro.TMP_Text>().alpha = alpha;
        }

        private RawImage Picture(string key, Transform parent, RawImage old, StageCue cue, bool immediate)
        {
            Complete(key);
            var next = Art(parent, key, cue);
            bool wipe = cue.transition == "wipe";
            if (key == "cg" && next == null) portraits.gameObject.SetActive(true);
            Animate(key, immediate ? 0 : cue.seconds, t =>
            {
                if (next != null)
                {
                    Cover(next, key == "bg" ? pan : null, Pan, wipe ? cue.from : "", t);
                    Paint(next, wipe ? 1 : t);
                }
                else Paint(old, 1 - t);
                if (t >= 1)
                {
                    Remove(old);
                    if (key == "cg") portraits.gameObject.SetActive(next == null);
                }
            });
            return next;
        }

        private void Cover(RawImage image, StageCue motion, float progress, string wipe, float t)
        {
            if (image == null || image.texture == null) return;
            float ratio = image.texture.width / (float)image.texture.height / stage.Aspect;
            Vector2 extent = new Vector2(Mathf.Min(1, 1 / ratio), Mathf.Min(1, ratio));
            Vector2 origin = (Vector2.one - extent) * .5f;
            switch (motion?.direction)
            {
                case "left": origin.x = (1 - extent.x) * progress; break;
                case "right": origin.x = (1 - extent.x) * (1 - progress); break;
                case "up": origin.y = (1 - extent.y) * (1 - progress); break;
                case "down": origin.y = (1 - extent.y) * progress; break;
            }
            Vector2 min = Vector2.zero, max = Vector2.one;
            switch (wipe)
            {
                case "left": max.x = t; break;
                case "right": min.x = 1 - t; break;
                case "up": min.y = 1 - t; break;
                case "down": max.y = t; break;
            }
            image.rectTransform.anchorMin = min;
            image.rectTransform.anchorMax = max;
            image.uvRect = new Rect(origin + extent * min, extent * (max - min));
        }

        private void Portrait(int i, StageCue item, string speaker, bool immediate, float exit, StageAnimation preset)
        {
            var actor = cast[i];
            if (item != null && item.Empty) item = null;
            var before = actor.item;
            if (item == null && before == null) return;
            string side = Sides[i];
            float light = speaker == side || (string.IsNullOrEmpty(speaker) && item?.Resident != true) ? 1 : .8f;
            float opacity = item?.Resident == true ? item.opacity : 1;
            bool sameActor = before != null && item != null && before.speaker == item.speaker && before.id == item.id;
            bool same = sameActor && before.expression == item.expression;
            if (preset == null && sameActor && (same || actor.entering) && before.x == item.x && before.y == item.y &&
                before.scale == item.scale && before.flip == item.flip)
            {
                // An automatic # may immediately deliver dialogue, a new expression and focus.
                // Transfer the in-flight pose instead of restarting or finishing the entrance.
                actor.light = light;
                actor.item = item;
                if (!same)
                {
                    Remove(actor.image);
                    actor.image = Art(portraits, "portrait", item);
                    Layout(actor);
                }
                Paint(actor.image, actor.alpha, light);
                return;
            }
            Complete(side);
            var old = actor.image;
            float oldAlpha = actor.alpha, oldLight = actor.light;
            actor.item = item;
            actor.image = same ? old : Art(portraits, "portrait", item);
            actor.light = light;
            if (item == null && preset != null)
            {
                Animate(side, immediate ? 0 : preset.seconds, t =>
                {
                    if (t >= 1) { Remove(old); return; }
                    var sample = preset.Evaluate(t);
                    old.rectTransform.anchoredPosition = Pixels(sample.Offset);
                    old.rectTransform.localScale = new Vector3(sample.Scale, sample.Scale, 1);
                    Paint(old, oldAlpha * sample.Opacity, oldLight);
                });
                return;
            }
            float duration = item == null ? exit : same || old == null ? .3f : .15f;
            Vector3 end = item == null ? actor.pose : new Vector3(Centers[i] + .01f * item.x, .04f + .01f * item.y, .016f * item.scale);
            Vector3 start = same ? actor.pose : old == null ? end + .02f * Vector3.up : end;
            actor.entering = preset != null;
            Animate(side, immediate ? 0 : preset?.seconds ?? duration, t =>
            {
                if (!same) Paint(old, oldAlpha * (1 - t), oldLight);
                if (preset != null && t < 1)
                {
                    var sample = preset.Evaluate(t);
                    actor.pose = new Vector3(end.x + sample.Offset.x, end.y - sample.Offset.y, end.z * sample.Scale);
                    actor.alpha = sample.Opacity;
                }
                else
                {
                    actor.pose = Vector3.Lerp(start, end, Mathf.SmoothStep(0, 1, t));
                    actor.alpha = opacity * (same ? 1 : t);
                    actor.entering = false;
                }
                Layout(actor);
                Paint(actor.image, actor.alpha, actor.light);
                if (!same && t >= 1) Remove(old);
            });
        }

        private void Layout(Actor actor)
        {
            if (actor.image == null) return;
            var rect = actor.image.rectTransform;
            var texture = actor.image.texture;
            float height = stage.Height * actor.pose.z;
            rect.pivot = new Vector2(.5f, 1);
            rect.anchorMin = rect.anchorMax = new Vector2(actor.pose.x, 1 - actor.pose.y);
            rect.sizeDelta = new Vector2(height * (texture != null ? texture.width / (float)texture.height : .4f), height);
            rect.anchoredPosition = actor.motion * stage.Height;
            actor.image.uvRect = actor.item.flip ? new Rect(1, 0, -1, 1) : new Rect(0, 0, 1, 1);
        }

        private void Shot(StageCue cue)
        {
            switch (cue.name)
            {
                case "flash":
                    Animate("flash", cue.seconds, t => flash.color = cue.Paint((1 - t) * (1 - t)));
                    break;
                case "shake":
                    Animate("shake", cue.seconds, t =>
                    {
                        float angle = (float)random.NextDouble() * 2 * Mathf.PI;
                        Camera(zoom, new Vector2(Mathf.Cos(angle), Mathf.Sin(angle)) * (cue.strength * .04f * (1 - t)));
                    });
                    break;
                case "portraitmotion":
                    var actor = cast[Array.IndexOf(Sides, cue.side)];
                    Animate("motion" + cue.side, cue.seconds, t =>
                    {
                        float pulse = Mathf.Sin(Mathf.PI * t);
                        switch (cue.motion)
                        {
                            case "hop": actor.motion = Vector2.up * (.04f * pulse); break;
                            case "nod": actor.motion = Vector2.down * (.03f * pulse); break;
                            case "shiver": actor.motion = Vector2.right * (.009f * Mathf.Sin(16 * Mathf.PI * t) * pulse); break;
                            case "flinch": actor.motion = new Vector2(cue.side == "left" ? -.02f : .02f, -.012f) * Mathf.Sin(Mathf.PI * Mathf.Sqrt(t)); break;
                        }
                        if (t >= 1) actor.motion = Vector2.zero;
                        Layout(actor);
                    });
                    break;
            }
        }
    }
}
