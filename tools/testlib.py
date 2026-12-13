"""The differential test model shared by golden.py and test.py (docs/decisions.md D9).

A test is `tests/java/<pkg>/<Name>.java` declaring `package <pkg>;` (dots for
nested directories) with a `main`. Its result is a transcript: stdout, then
stderr and the exit status when they are not empty or zero. The golden is
that transcript, in `<Name>.out` next to the source.

Optional header lines in the source, before `package`:

    // ARGS: a b c          program arguments, split on spaces
    // VMARGS: -Xmx16m      extra arguments for both VMs
    // TIMEOUT: 120         seconds, default 60
    // ORACLE: modern       bless on JDK 19+ (docs/decisions.md D9: float printing)
    // NEEDS: net           sockets: inside LazyOS, only under `lazyos_test.py --net`
                            `not-lazyos` never inside LazyOS; `windows` needs Windows;
                            `lazyos-net` only under `lazyos_test.py --net`;
                            `ui` runs on `lazyvm-ui` (lazy.ui, docs/ui.md);
                            `msg` runs on LazyOS's `lazyvm-ui` (Messenger, docs/msg.md),
                            inside LazyOS only under `lazyos_test.py --msg`;
                            `lazyos-msg` the same, but never outside LazyOS
    // BESIDE: serve        inside LazyOS, the class is first started in the background with
                            these arguments, its output judged against `<Name>.beside.out`
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

# The `NEEDS:` of the tests that run on lazyvm-ui, which links xui and, on LazyOS, Messenger.
UI_NEEDS = ("ui", "msg", "lazyos-msg")
import javac  # noqa: E402
import lazyrt  # noqa: E402
from common import DIST, EXE, LAZYAPI_SRC, LAZYRT_CLASSES, MSG_GEN, ROOT, TESTS_CLASSES, TESTS_SRC, die, java_sources  # noqa: E402

DEFAULT_TIMEOUT = 60
TIMEOUT_MARK = "--- timeout"
# A test that bounds its own calls prints this and halts when one passes its limit.
HUNG_MARK = "--- hung"


@dataclass
class Test:
    source: Path
    main_class: str
    args: list[str] = field(default_factory=list)
    vm_args: list[str] = field(default_factory=list)
    timeout: int = DEFAULT_TIMEOUT
    needs: str = ""
    modern_oracle: bool = False
    #: The arguments of the same class started beside it, or None (`BESIDE:`).
    beside: list[str] | None = None

    @property
    def golden(self) -> Path:
        return self.source.with_suffix(".out")

    @property
    def beside_golden(self) -> Path:
        return self.source.with_suffix(".beside.out")

    @property
    def name(self) -> str:
        return self.main_class

    @property
    def is_lazy(self) -> bool:
        """`lazy.*` tests have hand-written goldens and never run on the oracle."""
        return self.main_class.startswith("lazy.")


def parse_test(source: Path) -> Test:
    if not source.is_relative_to(TESTS_SRC):
        die(f"{source} is not under {TESTS_SRC}")
    rel =source.relative_to(TESTS_SRC).with_suffix("")
    test = Test(source, ".".join(rel.parts))
    for line in source.read_text(encoding="utf-8").splitlines():
        if not line.startswith("//"):
            break
        key, _, value = line[2:].strip().partition(":")
        if key == "ARGS":
            test.args = value.split()
        elif key == "VMARGS":
            test.vm_args = value.split()
        elif key == "ORACLE":
            if value.strip() != "modern":
                die(f"{source}: ORACLE must be 'modern', got {value.strip()!r}")
            test.modern_oracle = True
        elif key == "NEEDS":
            test.needs = value.strip()
        elif key == "BESIDE":
            test.beside = value.split()
        elif key == "TIMEOUT":
            if not value.strip().isdigit():
                die(f"{source}: TIMEOUT must be whole seconds, got {value.strip()!r}")
            test.timeout = int(value)
    return test


def discover(filters: list[str] | None = None, paths: list[Path] | None = None) -> list[Test]:
    """Tests under tests/java whose class name contains one of `filters`."""
    sources = java_sources(TESTS_SRC) if not paths else [
        s for p in paths for s in ([p] if p.is_file() else java_sources(p))]
    tests = [parse_test(s.resolve()) for s in sources]
    if filters:
        tests = [t for t in tests if any(f in t.main_class for f in filters)]
    return tests


def build(tests: list[Test], rebuild_lazyrt: bool = True) -> None:
    """Build lazyrt, then compile every test against it, never the JDK."""
    if rebuild_lazyrt or not LAZYRT_CLASSES.is_dir():
        lazyrt.build()
    compile_siesta()
    javac.compile([t.source for t in tests], TESTS_CLASSES, bootclasspath=LAZYRT_CLASSES,
                  classpath=[TESTS_CLASSES], sourcepath=[TESTS_SRC, MSG_GEN, LAZYAPI_SRC])
    copy_resources()


def api_sources() -> list[Path]:
    """What lazy-api.jar holds, for the tests: the generated classes of the IDLs they use
    (tests/msg/gen) and `lazy.os`."""
    return java_sources(MSG_GEN) + java_sources(LAZYAPI_SRC)


def compile_siesta() -> None:
    """The Siesta halves of tests (`tests/java/**/*.sie`, docs/msg.md section 9), compiled by
    siestac into the test classes first, so a Java test can call them. They see the class
    library and the generated Messenger classes, never the Java tests."""
    sources = sorted(TESTS_SRC.rglob("*.sie"))
    if not sources:
        return
    javac.compile(api_sources(), TESTS_CLASSES, bootclasspath=LAZYRT_CLASSES)
    if subprocess.run(["cargo", "build", "-q", "-p", "siesta"]).returncode != 0:
        die("cargo build -p siesta failed")
    siestac = ROOT / "target" / "debug" / f"siestac{EXE}"
    cp = os.pathsep.join([str(DIST / "lazyrt.jar"), str(TESTS_CLASSES)])
    done = subprocess.run([str(siestac), "-cp", cp, "-d", str(TESTS_CLASSES), *map(str, sources)])
    if done.returncode != 0:
        die("siestac failed")


def copy_resources() -> None:
    """Every file under tests/java that is not a source or a golden is a
    resource of its package and goes next to the classes."""
    for path in TESTS_SRC.rglob("*"):
        if path.is_file() and path.suffix not in (".java", ".sie", ".out", ".md"):
            target = TESTS_CLASSES / path.relative_to(TESTS_SRC)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)


def tests_jar() -> Path:
    """The compiled tests and their resources as one jar, for `--jar` runs."""
    return lazyrt.write_jar(TESTS_CLASSES, TESTS_CLASSES.parent / "tests.jar")


def close_line(text: str) -> str:
    """End `text` on a line boundary so the next marker starts its own line."""
    if not text or text.endswith("\n"):
        return text
    return text + "\n--- no newline at end ---\n"


def transcript(stdout: str, stderr: str, code: int) -> str:
    """The comparable result of one run, with line endings normalized."""
    out = stdout.replace("\r\n", "\n")
    err = stderr.replace("\r\n", "\n")
    if err:
        out = close_line(out) + "--- stderr ---\n" + err
    if code != 0:
        out = close_line(out)
        out += f"--- exit {code} ---\n"
    return out


def run(cmd: list[str], test: Test, classpath: Path = TESTS_CLASSES) -> str:
    """Run one VM command line for `test` and return its transcript."""
    try:
        done = subprocess.run([*cmd, *test.vm_args, "-cp", str(classpath),
                               test.main_class, *test.args],
                              capture_output=True, timeout=test.timeout)
    except subprocess.TimeoutExpired as e:
        # The mark comes first: golden.py refuses any result that starts with it. What the run had
        # printed shows how far it got.
        partial = transcript((e.stdout or b"").decode("utf-8", "replace"),
                             (e.stderr or b"").decode("utf-8", "replace"), 0)
        return f"{TIMEOUT_MARK} after {test.timeout} s ---\n{partial}"
    return transcript(done.stdout.decode("utf-8", "replace"),
                      done.stderr.decode("utf-8", "replace"), done.returncode)
