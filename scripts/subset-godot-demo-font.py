# /// script
# dependencies = ["fonttools==4.63.0"]
# ///
"""Build the compact OFL font for the Godot examples from the upstream release."""

import argparse
from hashlib import sha256
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "godot/addons/ktory/examples"
DESTINATION = EXAMPLES / "minimal_ui/fonts"
FONT_SHA256 = "2a2eae2628df83556c54018c41e20fa532c1b862c5256ae8b3f23feb918d12ca"
LICENSE_SHA256 = "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2"
FAMILY = "Ktory Demo Serif"
POSTSCRIPT = "KtoryDemoSerif-Regular"


def read_release_file(path: Path, expected_hash: str) -> bytes:
    data = path.read_bytes()
    if sha256(data).hexdigest() != expected_hash:
        raise SystemExit(f"{path} does not match the pinned Noto Serif CJK release.")
    return data


def example_codepoints() -> set[int]:
    files = [ROOT / "samples/sample.ktr"]
    for path in EXAMPLES.rglob("*"):
        if (
            path.is_file()
            and "generated" not in path.relative_to(EXAMPLES).parts
            and path.name.endswith((".gd", ".tscn", ".ktr", ".ktr.inc"))
        ):
            files.append(path)
    return set(range(0x20, 0x7F)) | {
        ord(char)
        for path in files
        for char in path.read_text(encoding="utf-8")
        if char.isprintable() or (char.isspace() and char not in "\t\r\n")
    }


def rename_and_license(font: TTFont, license_text: str) -> str:
    names = font["name"]
    copyright_notice = names.getDebugName(0)
    replacements = {
        1: FAMILY,
        3: f"2.003;{POSTSCRIPT}",
        4: FAMILY,
        6: POSTSCRIPT,
        13: license_text,
    }
    for record in names.names:
        if record.nameID in replacements:
            record.string = replacements[record.nameID]

    cff = font["CFF "].cff
    cff.fontNames = [POSTSCRIPT]
    top = cff.topDictIndex[0]
    top.FamilyName = FAMILY
    top.FullName = FAMILY
    for index, subfont in enumerate(top.FDArray):
        subfont.FontName = f"{POSTSCRIPT}-{index}"

    return f"{copyright_notice}\n\n{license_text}"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("font", type=Path, help="NotoSerifCJKsc-Regular.otf from Serif2.003")
    parser.add_argument("license", type=Path, help="Serif/LICENSE from Serif2.003")
    args = parser.parse_args()

    read_release_file(args.font, FONT_SHA256)
    license_text = read_release_file(args.license, LICENSE_SHA256).decode("utf-8")
    codepoints = example_codepoints()
    with TTFont(args.font, recalcTimestamp=False) as font:
        missing = codepoints.difference(font.getBestCmap())
        if missing:
            labels = " ".join(f"U+{point:04X}" for point in sorted(missing))
            raise SystemExit(f"Upstream font is missing example glyphs: {labels}")

        options = subset.Options()
        options.layout_features = ["*"]
        options.name_IDs = list(range(15))
        options.name_languages = ["*"]
        subsetter = subset.Subsetter(options)
        subsetter.populate(unicodes=codepoints)
        subsetter.subset(font)
        full_notice = rename_and_license(font, license_text)

        DESTINATION.mkdir(parents=True, exist_ok=True)
        font.save(DESTINATION / "KtoryDemoSerif.otf")
        (DESTINATION / "OFL.txt").write_text(full_notice, encoding="utf-8")
    print(f"Built Ktory Demo Serif with {len(codepoints)} Unicode characters")


if __name__ == "__main__":
    main()
