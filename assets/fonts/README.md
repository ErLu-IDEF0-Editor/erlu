# Bundled fonts

- `DejaVuSans.ttf`: DejaVu Sans, under `LICENSE-DejaVu.txt`.
- `NotoSansSC.ttf`: Noto Sans SC, instantiated at regular weight 400 from the official Google Fonts
  repository (`ofl/notosanssc/NotoSansSC[wght].ttf`), under `LICENSE-NotoSansSC.txt`.
  Full character coverage is retained so Chinese model labels and exports do not depend on system fonts.
  Regenerate with `scripts/build_cjk_font.py /path/to/NotoSansSC-variable.ttf`
  using fontTools; the unmodified variable source is available from
  https://github.com/google/fonts/tree/main/ofl/notosanssc.
- `ErluDisplay.ttf`: derivative of DejaVu Sans under the same license, renamed
  ErluDisplay. It adds private-use cmap aliases for Arabic presentation forms.
  `scripts/build_display_font.py` regenerates it with fontTools, from the repository root:
  `nix-shell -p python3Packages.fonttools --run 'python3 scripts/build_display_font.py'`.

- `ErluHangul.ttf` contains the Hangul glyphs of Noto Sans KR at weight 400.
  The renamed subset is covered by `LICENSE-NotoSansKR.txt`.
  Regenerate it with `python3 scripts/build_hangul_font.py /path/to/NotoSansKR-variable.ttf`.
  The [original variable font and OFL notice](https://github.com/google/fonts/tree/main/ofl/notosanskr)
  are available from Google Fonts.

The aliases are used only by egui's display adapter. They prevent HarfRust from
reversing already shaped/reordered Arabic labels again. Documents, translations,
API responses, copied/saved reports and SVG/PDF retain logical Unicode text.
