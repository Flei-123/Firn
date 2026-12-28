# SPDX-License-Identifier: MPL-2.0
"""Flattens one mockup SVG (fills, strokes, masks, clips, opacity) into plain filled outlines."""
import re
import xml.etree.ElementTree as ET

import pathops
from fontTools.misc.transform import Transform
from fontTools.pens.transformPen import TransformPen
from fontTools.svgLib.path import parse_path

CAPS = {"round": pathops.LineCap.ROUND_CAP}
JOINS = {"round": pathops.LineJoin.ROUND_JOIN}
INHERITED = ("fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "fill-rule")
ROLES = {"currentColor": "ink", "#ffb340": "warn"}


def rect_d(el):
    x, y = float(el.get("x", 0)), float(el.get("y", 0))
    w, h = float(el.get("width")), float(el.get("height"))
    r = min(float(el.get("rx", 0)), w / 2, h / 2)
    if r <= 0:
        return f"M{x} {y}h{w}v{h}h{-w}z"
    return (f"M{x + r} {y}h{w - 2 * r}a{r} {r} 0 0 1 {r} {r}v{h - 2 * r}a{r} {r} 0 0 1 {-r} {r}"
            f"h{2 * r - w}a{r} {r} 0 0 1 {-r} {-r}v{2 * r - h}a{r} {r} 0 0 1 {r} {-r}z")


def shape_d(el):
    tag = el.tag
    if tag == "path":
        return el.get("d")
    if tag == "rect":
        return rect_d(el)
    cx, cy, r = float(el.get("cx")), float(el.get("cy")), float(el.get("r"))
    return f"M{cx - r} {cy}a{r} {r} 0 1 0 {2 * r} 0a{r} {r} 0 1 0 {-2 * r} 0z"


def transform_of(el, base):
    for name, args in re.findall(r"(\w+)\(([^)]*)\)", el.get("transform", "")):
        v = [float(n) for n in re.split(r"[ ,]+", args.strip())]
        if name == "translate":
            base = base.translate(v[0], v[1] if len(v) > 1 else 0)
        else:
            cx, cy = (v[1], v[2]) if len(v) > 1 else (0, 0)
            base = base.translate(cx, cy).rotate(v[0] * 3.141592653589793 / 180).translate(-cx, -cy)
    return base


def outline(d, matrix, rule):
    path = pathops.Path(fillType=pathops.FillType.EVEN_ODD if rule == "evenodd" else pathops.FillType.WINDING)
    parse_path(d, TransformPen(path.getPen(), matrix))
    return path


def stroked(d, matrix, style):
    path = outline(d, matrix, "nonzero")
    path.stroke(float(style.get("stroke-width", 1)), CAPS.get(style.get("stroke-linecap"), pathops.LineCap.BUTT_CAP),
                JOINS.get(style.get("stroke-linejoin"), pathops.LineJoin.MITER_JOIN), 4)
    path.convertConicsToQuads()
    return path


def union(paths):
    total = pathops.simplify(paths[0], clockwise=False)
    for path in paths[1:]:
        total = pathops.op(total, pathops.simplify(path, clockwise=False), pathops.PathOp.UNION)
    return total


class Flattener:
    def __init__(self, svg):
        self.root = ET.fromstring(svg.replace("<svg ", "<svg xmlns:x='x' ", 1))
        self.masks = {m.get("id"): m for m in self.root.iter("mask")}
        self.clips = {c.get("id"): c for c in self.root.iter("clipPath")}
        self.layers = []

    def run(self):
        for child in self.root:
            self.walk(child, {}, Transform(), 1.0, [])
        return self.layers

    def cut_of(self, mask_id):
        """The black part of a mask: everything it removes."""
        parts = []
        for el in list(self.masks[mask_id])[1:]:
            self.gather(el, {}, Transform(), parts)
        return union(parts)

    def gather(self, el, style, matrix, parts):
        style = {**style, **{k: el.get(k) for k in INHERITED if el.get(k)}}
        matrix = transform_of(el, matrix)
        if el.tag == "g":
            for child in el:
                self.gather(child, style, matrix, parts)
            return
        if style.get("fill", "none") != "none":
            parts.append(outline(shape_d(el), matrix, style.get("fill-rule")))
        if style.get("stroke"):
            parts.append(stroked(shape_d(el), matrix, style))

    def walk(self, el, style, matrix, alpha, cuts):
        if el.tag in ("mask", "clipPath", "text"):
            return
        style = {**style, **{k: el.get(k) for k in INHERITED if el.get(k)}}
        matrix = transform_of(el, matrix)
        alpha *= float(el.get("opacity", 1))
        if el.get("mask"):
            cuts = cuts + [self.cut_of(el.get("mask")[5:-1])]
        clip = el.get("clip-path")
        if clip:
            cuts = cuts + [("keep", self.clip_shape(clip[5:-1]))]
        if el.tag == "g":
            for child in el:
                self.walk(child, style, matrix, alpha, cuts)
            return
        self.emit(el, style, matrix, alpha, cuts)

    def clip_shape(self, clip_id):
        return union([outline(shape_d(c), Transform(), None) for c in self.clips[clip_id]])

    def emit(self, el, style, matrix, alpha, cuts):
        for kind in ("fill", "stroke"):
            paint = style.get(kind, "none")
            if paint == "none" or paint == "#000":
                continue
            d = shape_d(el)
            path = outline(d, matrix, style.get("fill-rule")) if kind == "fill" else stroked(d, matrix, style)
            self.add(ROLES.get(paint, "ink"), alpha, path, cuts)

    def add(self, role, alpha, path, cuts):
        path = pathops.simplify(path, clockwise=False)
        for cut in cuts:
            if isinstance(cut, tuple):
                path = pathops.op(path, cut[1], pathops.PathOp.INTERSECTION)
            else:
                path = pathops.op(path, cut, pathops.PathOp.DIFFERENCE)
        if not list(path.segments):
            return
        key = (role, round(alpha * 255))
        if self.layers and self.layers[-1][0] == key:
            self.layers[-1][1] = pathops.op(self.layers[-1][1], path, pathops.PathOp.UNION)
        else:
            self.layers.append([key, path])
