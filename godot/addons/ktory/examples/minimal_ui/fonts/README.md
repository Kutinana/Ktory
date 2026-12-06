# Ktory Demo Serif

`KtoryDemoSerif.otf` is a subset of Noto Serif CJK SC Regular 2.003. It covers the checked-in Godot examples and the canonical `samples/sample.ktr`, including the Chinese and Japanese text. The original font is copyright Adobe and the subset is distributed under the SIL Open Font License 1.1. The copyright notice and full license are in the font metadata and in [OFL.txt](OFL.txt). [Upstream release](https://github.com/notofonts/noto-cjk/releases/tag/Serif2.003)

After editing the demo text, regenerate from the repository root with the pinned upstream [OTF](https://raw.githubusercontent.com/notofonts/noto-cjk/Serif2.003/Serif/OTF/SimplifiedChinese/NotoSerifCJKsc-Regular.otf) and [license](https://raw.githubusercontent.com/notofonts/noto-cjk/Serif2.003/Serif/LICENSE).

```sh
uv run scripts/subset-godot-demo-font.py /path/to/NotoSerifCJKsc-Regular.otf /path/to/LICENSE
```

The font importer allows system fallbacks. To support new characters on systems with limited fonts, assign a font with the needed character coverage to the example theme.
