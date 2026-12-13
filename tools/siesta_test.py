"""The Siesta suite (docs/siesta.md section 10).

    python tools/siesta_test.py [--filter text] [--bless] [--no-unit] [--lazyos <checkout>]

A test is `tests/siesta/<area>/<Name>.sie`; its top level is class `<Name>`.
Each is compiled once by `siestac` and run on LazyVM, whose transcript must
equal `<Name>.out`. When a Java 8 oracle is found (`LAZYVM_ORACLE_JAVA`, else
`java` on PATH if it is Java 8), the same classes also run there with
`-Xverify:all`, which checks every stack map siestac writes, and must print
the same. A `<Name>.java` beside the test is its mirror: compiled by javac and
run on the oracle, it must print the same too, which ties Siesta's semantics
to Java's. `--bless` writes `.out` from the oracle run, for review.

The oracle runs with `dist/lazyrt.jar` on its class path, after the JDK's
own classes, so `lazy.*` code written in Java (`lazy.async.Loop.home`) is
there. A test whose first lines say `// NEEDS: lazyvm` uses LazyVM's natives
(the loop) and runs on LazyVM only, against a reviewed golden; one saying
`// NEEDS: ui` drives `lazy.ui` headless and runs on `lazyvm-ui` only.
`// NEEDS: not-lazyos` keeps a test out of `--lazyos`, as `testlib`'s marker does.

A program of several files is a folder `tests/siesta/<area>/<Name>/`: its
`<Name>.sie` holds `main` and is given to siestac first, the other `.sie`
files in it follow, and its golden is `<Name>/<Name>.out`.

`tests/siesta/bad/<Name>.sie` must fail to compile with the messages in
`<Name>.err`, one `line:col: message` per line.

`tests/siesta/projects/` holds projects with a `siesta.toml`
(docs/siesta-build.md); `tools/siesta_projects.py` checks them, under the
filter `projects`.

The Rust tests that need `dist/lazyrt.jar` (`cargo test -p siesta --
--ignored`) run first, after the jar is built, unless `--no-unit`.

`--lazyos <LazyOS checkout>` runs the chosen tests inside a LazyOS boot instead
(`tools/siesta_lazyos.py`): the msg tests through LazyOS's own Messenger.
"""

from __future__ import annotations

import argparse
import functools
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import javac  # noqa: E402
import lazyrt  # noqa: E402
import siesta_projects  # noqa: E402
from common import BUILD, DIST, EXE, LAZYRT_CLASSES, ROOT, cargo_build_launcher, die, lazyvm_exe  # noqa: E402
import testlib  # noqa: E402
from testlib import transcript  # noqa: E402

TESTS = ROOT / "tests" / "siesta"
OUT = BUILD / "siesta"
TIMEOUT = 60
# `// NEEDS: ui` tests drive lazy.ui headless on lazyvm-ui, with the font the
# lazy.ui tests use, so they run on LazyVM only.
UI_FLAGS = ["-Dlazy.ui=headless", f"-Dsiesta.font={ROOT / 'tests' / 'java' / 'lazy' / 'ui' / 'DroidSans.ttf'}"]
ORACLE_FLAGS = ["-Xmx256m", "-Xverify:all", "-XX:+IgnoreUnrecognizedVMOptions",
                "-XX:-ShowCodeDetailsInExceptionMessages"]


def siestac(release: bool = False) -> Path:
    """The debug build compiles the tests; project runs need the release one,
    whose sibling `lazyvm` is the release VM the suite builds."""
    return ROOT / "target" / ("release" if release else "debug") / f"siestac{EXE}"


def oracle_java() -> str | None:
    """The Java 8 oracle, or None when this machine has none (CI)."""
    import golden
    try:
        return golden.oracle(False)
    except SystemExit:
        return None


@functools.cache
def ui_vm() -> Path:
    """lazyvm-ui, built the first time a `// NEEDS: ui` test runs."""
    return cargo_build_launcher(ui=True)


@functools.cache
def msg_classes() -> Path:
    """The generated Messenger classes the msg tests use (tests/msg/gen), compiled once."""
    out = OUT / "msg-gen"
    javac.compile(testlib.api_sources(), out, bootclasspath=LAZYRT_CLASSES)
    return out


def compile_path() -> str:
    """What siestac compiles against: the class library and the generated Messenger classes."""
    return os.pathsep.join([str(DIST / "lazyrt.jar"), str(msg_classes())])


def run(cmd: list[str]) -> str:
    try:
        done = subprocess.run(cmd, capture_output=True, timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        return f"--- timeout after {TIMEOUT} s ---\n"
    return transcript(done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace"),
                      done.returncode)


def is_program(src: Path) -> bool:
    """Whether `src` is the main file of a several-file program."""
    return src.parent.name == src.stem


def program_part(src: Path) -> bool:
    """Whether `src` is one of a program's other files, compiled with its main file."""
    # Compared by name, not exists(): Windows would find `Classes.sie` for `classes/classes.sie`.
    main = f"{src.parent.name}.sie"
    return src.name != main and any(p.name == main for p in src.parent.iterdir())


def compile_test(src: Path, out: Path) -> str | None:
    """Compiles one test; the compiler's messages on failure."""
    out.mkdir(parents=True, exist_ok=True)
    files = [src]
    if is_program(src):
        files += sorted(p for p in src.parent.glob("*.sie") if p != src)
    done = subprocess.run([str(siestac()), "-cp", compile_path(), "-d", str(out), *map(str, files)],
                          capture_output=True)
    if done.returncode != 0:
        return done.stderr.decode("utf-8", "replace")
    return None


def messages(stderr: str, src: Path) -> list[str]:
    """`line:col: message` lines from siestac's output for `src`."""
    prefix = str(src) + ":"
    return [line[len(prefix):] for line in stderr.splitlines() if line.startswith(prefix)]


def check_bad(src: Path) -> str | None:
    done = subprocess.run([str(siestac()), "check", "-cp", compile_path(), str(src)],
                          capture_output=True)
    if done.returncode == 0:
        return "compiled, but should not"
    got = messages(done.stderr.decode("utf-8", "replace"), src)
    want = [l for l in src.with_suffix(".err").read_text(encoding="utf-8").splitlines() if l.strip()]
    return None if got == want else f"messages\n  got:  {got}\n  want: {want}"


def mirror(src: Path, java: str) -> str | None:
    """The oracle transcript of the test's Java mirror, if it has one."""
    jsrc = src.with_suffix(".java")
    if not jsrc.exists():
        return None
    out = OUT / "mirror" / src.parent.name / src.stem
    javac.compile([jsrc], out)
    return run([java, *ORACLE_FLAGS, "-cp", str(out), src.stem])


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--filter", default="")
    ap.add_argument("--bless", action="store_true")
    ap.add_argument("--no-unit", action="store_true")
    ap.add_argument("--lazyos", type=Path, help="run inside a boot of this LazyOS checkout")
    args = ap.parse_args()

    lazyrt.build()
    if subprocess.run(["cargo", "build", "-p", "siesta", "-p", "launcher", "--release"]).returncode != 0 \
            or subprocess.run(["cargo", "build", "-p", "siesta"]).returncode != 0:
        die("cargo build failed")
    if not args.no_unit and subprocess.run(["cargo", "test", "-p", "siesta", "--", "--ignored"]).returncode != 0:
        die("siesta's jar tests failed")
    vm = lazyvm_exe(True)
    java = oracle_java()
    if java is None:
        print("note: no Java 8 oracle; checking LazyVM against the goldens only")

    tests = sorted(p for p in TESTS.rglob("*.sie")
                   if args.filter in str(p.relative_to(TESTS)) and not program_part(p)
                   and p.relative_to(TESTS).parts[0] != "projects")
    if args.lazyos is not None:
        import siesta_lazyos
        sys.exit(1 if siesta_lazyos.run(args.lazyos, tests, TESTS) else 0)
    results = [(src.relative_to(TESTS).as_posix(), run_one(src, vm, java, args.bless)) for src in tests]
    if "projects".startswith(args.filter) or args.filter.startswith("projects"):
        results += siesta_projects.run_all(siestac(release=True), vm, java)
    failed = 0
    for name, problem in results:
        if problem:
            failed += 1
            print(f"FAIL {name}: {problem}")
        else:
            print(f"ok   {name}")
    print(f"{len(results) - failed} passed, {failed} failed")
    sys.exit(1 if failed else 0)


def run_one(src: Path, vm: Path, java: str | None, bless: bool) -> str | None:
    return check_bad(src) if src.parent.name == "bad" else run_test(src, vm, java, bless)


def run_test(src: Path, vm: Path, java: str | None, bless: bool) -> str | None:
    out = OUT / "classes" / src.parent.name / src.stem
    err = compile_test(src, out)
    if err:
        return "compile error\n" + err
    golden = src.with_suffix(".out")
    head = src.read_text(encoding="utf-8")[:400]
    ui = "// NEEDS: ui" in head
    lazyvm_only = ui or "// NEEDS: lazyvm" in head
    cp = os.pathsep.join([str(out), compile_path()])
    oracle = run([java, *ORACLE_FLAGS, "-cp", cp, src.stem]) if java and not lazyvm_only else None
    if bless and not lazyvm_only:
        if oracle is None:
            return "--bless needs the Java 8 oracle"
        golden.write_text(oracle, encoding="utf-8", newline="\n")
    if not golden.exists():
        return f"no golden {golden.name}: run with --bless on a machine with the oracle"
    want = golden.read_text(encoding="utf-8")
    if oracle is not None and oracle != want:
        return f"oracle (-Xverify:all) differs from the golden:\n{oracle}"
    if java is not None and not lazyvm_only:
        m = mirror(src, java)
        if m is not None and m != want:
            return f"the Java mirror prints something else:\n{m}"
    flags = UI_FLAGS if ui else []
    if ui:
        vm = ui_vm()
    got = run([str(vm), f"-Xbootclasspath:{DIST / 'lazyrt.jar'}", *flags,
               "-cp", os.pathsep.join([str(out), str(msg_classes())]), src.stem])
    if got != want:
        return f"LazyVM differs from the golden:\n{got}"
    return None


if __name__ == "__main__":
    main()
