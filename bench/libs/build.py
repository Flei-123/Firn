"""Builds the Firn harnesses and the reference harnesses into a work folder."""
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
LIBS = ("json", "zlib", "search", "png", "jpeg")


def run(cmd, **kw):
    subprocess.run(cmd, check=True, **kw)


def build_firn(out, lib):
    firnc = os.environ.get("FIRNC", os.path.join(ROOT, "compiler", "target", "release", "firnc"))
    binary = os.path.join(out, "firn_" + lib)
    env = dict(os.environ, FIRNLIB=os.path.join(ROOT, "lib"))
    run([firnc, "--opt-level=release-fast", "-o", binary, os.path.join(HERE, "firn", lib + ".fi")], env=env)


def build_ref(out, lib, simdjson):
    """`simdjson` is a folder with the amalgamated simdjson.h/.cpp; empty skips JSON."""
    binary = os.path.join(out, "ref_" + lib)
    ref = os.path.join(HERE, "ref")
    if lib == "json":
        if not simdjson:
            return
        obj = os.path.join(out, "simdjson.o")
        if not os.path.exists(obj):
            run(["g++", "-O3", "-DNDEBUG", "-c", os.path.join(simdjson, "simdjson.cpp"), "-o", obj])
        run(["g++", "-O3", "-DNDEBUG", "-I", ref, "-isystem", simdjson,
             os.path.join(ref, "json.cpp"), obj, "-o", binary])
    elif lib != "search":
        libs = {"zlib": ["-ldeflate"], "png": ["-lpng", "-ldeflate"], "jpeg": ["-ljpeg", "-ldeflate"]}[lib]
        run(["gcc", "-O2", "-I", ref, os.path.join(ref, lib + ".c"), "-o", binary] + libs)


def build(out, libs, simdjson):
    for lib in libs:
        build_firn(out, lib)
        build_ref(out, lib, simdjson)
