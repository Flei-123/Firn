"""Write a small variable CFF2 font (two masters, so the charstrings carry `blend`) built from an OTF.

usage: cff2_fixture.py <source.otf> <out.otf>
"""
import sys

from fontTools import varLib
from fontTools.designspaceLib import AxisDescriptor, DesignSpaceDocument, SourceDescriptor
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.t2CharStringPen import T2CharStringPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

GLYPHS = 120
MASTERS = ((100, 1.0), (900, 1.2))  # (weight, horizontal stretch)


def master(source, names, stretch):
    glyphs = source.getGlyphSet()
    charstrings, metrics = {}, {}
    for name in names:
        recording = DecomposingRecordingPen(glyphs)
        glyphs[name].draw(recording)
        width = round(glyphs[name].width * stretch)
        pen = T2CharStringPen(width, None)
        recording.replay(TransformPen(pen, (stretch, 0, 0, 1, 0, 0)))
        charstrings[name] = pen.getCharString()
        metrics[name] = (width, 0)
    builder = FontBuilder(source["head"].unitsPerEm, isTTF=False)
    builder.setupGlyphOrder(names)
    builder.setupCharacterMap({})
    builder.setupCFF("Fixture", {}, charstrings, {})
    builder.setupHorizontalMetrics(metrics)
    builder.setupHorizontalHeader(ascent=800, descent=-200)
    builder.setupNameTable({"familyName": "Fixture", "styleName": "Regular"})
    builder.setupOS2()
    builder.setupPost()
    return builder.font


def main():
    source = TTFont(sys.argv[1])
    names = source.getGlyphOrder()[:GLYPHS]
    space = DesignSpaceDocument()
    axis = AxisDescriptor()
    axis.tag, axis.name = "wght", "Weight"
    axis.minimum, axis.default, axis.maximum = MASTERS[0][0], MASTERS[0][0], MASTERS[-1][0]
    space.addAxis(axis)
    for weight, stretch in MASTERS:
        entry = SourceDescriptor()
        entry.font = master(source, names, stretch)
        entry.location = {"Weight": weight}
        space.addSource(entry)
    varLib.build(space)[0].save(sys.argv[2])


if __name__ == "__main__":
    main()
