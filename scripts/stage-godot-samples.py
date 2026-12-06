"""Stage the repository's Phosphorescence sample for Godot import and packaging."""

import argparse
from pathlib import Path
from shutil import copyfile


ROOT = Path(__file__).resolve().parents[1]
SHOWCASE = Path("addons/ktory/examples/phosphorescence")
MEDIA = ROOT / "src/Ktory.WebReader/wwwroot"
MUSIC_START = '#.playBgm("phosphorescence.mp3", volume=0.6, loop=true)'
CUE_SETUP = (
    '#.clock(name="Soundtrack", source="music.position")\n'
    '#.track(source="GodotSoundtrackCues", name="lyrics")'
)


def stage(project: Path) -> None:
    lines = (ROOT / "samples/sample.ktr").read_text(encoding="utf-8").split("\n")
    if lines.count(MUSIC_START) != 1:
        raise SystemExit("Expected one standalone Phosphorescence BGM start beat.")
    cues = (ROOT / "godot" / SHOWCASE / "soundtrack_cues.ktr.inc").read_text(encoding="utf-8")
    # Separate the media command from the clock and auxiliary track creation.
    after_music_start = lines.index(MUSIC_START) + 1
    lines[after_music_start:after_music_start] = CUE_SETUP.split("\n")
    showcase = "\n".join(lines).rstrip("\n")
    generated = project / SHOWCASE / "generated"
    generated.mkdir(parents=True, exist_ok=True)
    (generated / "sample.ktr").write_text(f"{showcase}\n\n{cues}", encoding="utf-8")
    for origin in (
        ROOT / "samples/ktory.tags.json",
        MEDIA / "audio/phosphorescence.mp3",
        MEDIA / "portraits/hakumei.webp",
        MEDIA / "portraits/phos.webp",
    ):
        copyfile(origin, generated / origin.name)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--project",
        type=Path,
        default=ROOT / "godot",
        help="Godot project root (defaults to the repository's godot/)",
    )
    args = parser.parse_args()
    stage(args.project)


if __name__ == "__main__":
    main()
