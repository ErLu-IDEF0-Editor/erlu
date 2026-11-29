"""Build the Erlu Hangul fallback from NotoSansKR[wght].ttf.

Run from the repository root with fontTools installed.
"""
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

font = TTFont(sys.argv[1])
hangul = set().union(
    range(0x1100, 0x1200),
    range(0x3130, 0x3190),
    range(0xA960, 0xA980),
    range(0xAC00, 0xD800),
)
settings = subset.Options()
settings.name_IDs = ["*"]
settings.name_languages = ["*"]
subsetter = subset.Subsetter(options=settings)
subsetter.populate(unicodes=hangul)
subsetter.subset(font)
instantiateVariableFont(font, {"wght": 400}, inplace=True, updateFontNames=True)
for record in font["name"].names:
    if record.nameID in {1, 3, 4, 6, 16, 21, 25}:
        name = "ErluHangul" if record.nameID in {6, 25} else "Erlu Hangul"
        record.string = name.encode(record.getEncoding())
font.save("assets/fonts/ErluHangul.ttf")
