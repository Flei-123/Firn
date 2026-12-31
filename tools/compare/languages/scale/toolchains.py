"""One class per compiler: where its program is and how it is checked and built.

A new compiler is a new class plus an entry in `TOOLCHAINS`.
"""
import os
from pathlib import Path


class Toolchain:
    def __init__(self, workspace: Path, tmp: Path):
        self.root = workspace / self.folder
        self.tmp = tmp
        self.env = dict(os.environ)
        self.exe = str(tmp / "app")

    def prepare(self):
        """The command that has to run once before the first measurement, if any."""
        return None


class Firn(Toolchain):
    folder = "firn"

    def __init__(self, workspace, tmp):
        super().__init__(workspace, tmp)
        self.env["FIRN_CACHE_DIR"] = self.env["XDG_CACHE_HOME"] = str(tmp / "cache")

    def commands(self):
        compiler = self.env["FIRNC"]
        build = lambda level: [compiler, f"--opt-level={level}", "-o", self.exe, "app.fi"]
        return {"check": [compiler, "check", "app.fi"], "dev": build("dev-fast"), "release": build("release-safe")}

    def source(self, package):
        return self.root / f"{package}.fi"


class Rust(Toolchain):
    folder = "rust"

    def __init__(self, workspace, tmp):
        super().__init__(workspace, tmp)
        self.env["CARGO_TARGET_DIR"] = str(tmp / "target")

    def commands(self):
        cargo = lambda *args: ["cargo", *args, "-q", "--offline"]
        return {"check": cargo("check", "--workspace"), "dev": cargo("build"), "release": cargo("build", "--release")}

    def source(self, package):
        return self.root / package / "src/lib.rs"


class Blood(Toolchain):
    folder = "blood"

    def __init__(self, workspace, tmp):
        super().__init__(workspace, tmp)
        self.blood = [self.env["BLOOD"], "--db", str(tmp / "db")]

    def prepare(self):
        return [*self.blood, "load", "."]

    def commands(self):
        build = lambda level: [*self.blood, "build", level, "app.main", "-o", self.exe]
        return {"check": [*self.blood, "check", "."], "dev": build("--dev"), "release": build("--release")}

    def source(self, package):
        return next(f for f in (self.root / package).rglob("*.blood") if "EDIT_BODY_MARKER" in f.read_text())


TOOLCHAINS = {"firn": Firn, "rust": Rust, "blood": Blood}
