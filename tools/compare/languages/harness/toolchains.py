"""Registry of the compared languages: how to build, check and cache. Add a language here."""
import os
import shutil


class Language:
    name = ""
    extension = ""
    variants = ()           # optimised build flavours measured at run time and for safety
    compile_modes = ()      # edit-loop commands measured on the generated project

    def environment(self, home):
        return {"HOME": home, "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}

    def prepare(self, source_dir, work_dir):
        """Copies one program into a fresh directory, so no build sees another's cache."""
        shutil.copytree(source_dir, work_dir, dirs_exist_ok=True)

    def build_command(self, variant, output):
        raise NotImplementedError

    def project_command(self, mode):
        raise NotImplementedError

    def version_command(self):
        raise NotImplementedError


class Firn(Language):
    name, extension = "firn", "fi"
    variants = ("release-safe", "release-fast")
    compile_modes = ("check", "dev", "release")
    compiler = "/tc/firn/bin/firnc"

    def environment(self, home):
        return dict(super().environment(home), FIRNLIB="/tc/firn/lib")

    def build_command(self, variant, output):
        return [self.compiler, f"--opt-level={variant}", "main.fi", "-o", output]

    def project_command(self, mode):
        if mode == "check":
            return [self.compiler, "check", "main.fi"]
        level = "dev" if mode == "dev" else "release-safe"
        return [self.compiler, f"--opt-level={level}", "main.fi", "-o", "out"]

    def version_command(self):
        return [self.compiler, "--help"]


class Rust(Language):
    name, extension = "rust", "rs"
    variants = ("release", "release-checked")
    compile_modes = ("check", "dev", "release")

    def environment(self, home):
        env = super().environment(home)
        env.update(PATH="/tc/rust/bin:/usr/bin:/bin", CARGO_HOME=os.path.join(home, "cargo"))
        return env

    def build_command(self, variant, output):
        checked = ["-C", "overflow-checks=on"] if variant == "release-checked" else []
        return ["rustc", "--edition=2021", "-C", "opt-level=3", *checked, "main.rs", "-o", output]

    def project_command(self, mode):
        args = {"check": ["check"], "dev": ["build"], "release": ["build", "--release"]}[mode]
        return ["cargo", *args, "--offline", "--quiet"]

    def version_command(self):
        return ["rustc", "-V"]


class Blood(Language):
    name, extension = "blood", "blood"
    variants = ("release",)
    compile_modes = ("check", "dev", "release")
    compiler = "/tc/blood/blood"

    def build_command(self, variant, output):
        return [self.compiler, "build", "-o", output]

    def project_command(self, mode):
        args = {"check": ["check"], "dev": ["build", "--dev", "-o", "out"], "release": ["build", "-o", "out"]}[mode]
        return [self.compiler, *args]

    def version_command(self):
        return [self.compiler, "--version"]


LANGUAGES = {language.name: language for language in (Firn(), Rust(), Blood())}
