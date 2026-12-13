"""The Siesta suite inside a LazyOS boot: `siesta_test.py --lazyos <checkout>` (plan-2 S10-07).

The chosen tests are compiled by siestac as on Windows, put in one jar with the generated
Messenger classes, and run by LazyOS's `tools/lazyvm/run.py` through `lazyos_test.py`'s stage,
on the `lazyvm-ui` that carries LazyOS's Messenger (`crates/lazyvm-lazyos`) for the msg tests
and the musl `lazyvm` for the others. Each run is judged against the test's golden. Tests that
drive `lazy.ui` headless (`NEEDS: ui`) and the compile-error tests stay on the host.
"""

from __future__ import annotations

import difflib
import shutil
from pathlib import Path

import lazyos_test
import lazyos_ui
import lazyrt
import siesta_test
from common import die

WORK = siesta_test.OUT / "lazyos"


def wanted(tests: list[Path]) -> list[Path]:
    """The tests that can run inside LazyOS."""
    def runs(t: Path) -> bool:
        head = t.read_text(encoding="utf-8")[:400]
        return "// NEEDS: ui" not in head and "// NEEDS: not-lazyos" not in head
    return [t for t in tests if t.parent.name != "bad" and runs(t)]


def jar(tests: list[Path]) -> Path:
    """Every test's classes and the generated Messenger classes, in one jar."""
    classes = WORK / "classes"
    shutil.rmtree(classes, ignore_errors=True)
    shutil.copytree(siesta_test.msg_classes(), classes)
    seen: dict[str, Path] = {}
    for src in tests:
        if src.stem in seen:
            die(f"{src} and {seen[src.stem]} would share the class {src.stem}")
        seen[src.stem] = src
        err = siesta_test.compile_test(src, classes)
        if err:
            die(f"{src}: compile error\n{err}")
    return lazyrt.write_jar(classes, WORK / "tests.jar")


def run(lazyos: Path, tests: list[Path], root: Path) -> int:
    """Run `tests` in one LazyOS boot; the number that failed."""
    tests = wanted(tests)
    if not tests:
        die("no Siesta test to run inside LazyOS")
    tests_jar = jar(tests)
    msg = [t for t in tests if t.parent.name == "msg"]
    ui = lazyos_ui.build(lazyos) if msg else None
    lazyos_test.stage(lazyos_test.build_musl(), tests_jar, ui_exe=ui)
    lines = [lazyos_test.command_line(t.stem, [], [], "lazyvm-ui" if t in msg else "lazyvm")
             for t in tests]
    out = lazyos_test.run_commands(lazyos, lines, 120, False)
    failed = 0
    for n, src in enumerate(tests, start=1):
        actual = lazyos_test.read_result(out, n)
        expected = src.with_suffix(".out").read_text(encoding="utf-8")
        name = src.relative_to(root).as_posix()
        if actual == expected:
            print(f"ok   {name} (LazyOS)")
            continue
        failed += 1
        print(f"FAIL {name} (LazyOS)")
        print("".join(difflib.unified_diff(expected.splitlines(True), actual.splitlines(True),
                                           "golden", "lazyos")), end="")
    print(f"{len(tests) - failed}/{len(tests)} passed inside LazyOS")
    return failed
