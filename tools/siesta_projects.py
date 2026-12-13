"""The project checks of the Siesta suite (docs/siesta-build.md, S17-02).

    python tools/siesta_test.py --filter projects

`tests/siesta/projects/` is copied to `build/siesta/projects/` first, so the
checks never write into `tests/`. There:

- `app` depends on the directory `shared` (a library: no `src/main.sie`)
  and on `lib/greet.jar`, which is compiled here from `greetlib/greet.sie`,
  given a signature file and a service file, and locked with `siestac add`.
  `app/run.out` is what `siestac run -- project` prints.
- `cycle/a` and `cycle/b` depend on each other.
- `clash` and its dependency `shared` both have a `src/text.sie`.

Each check returns a problem, or None when it passed.
"""

from __future__ import annotations

import hashlib
import os
import shutil
import subprocess
import tomllib
import zipfile
from pathlib import Path

from common import BUILD, DIST, ROOT

TESTS = ROOT / "tests" / "siesta" / "projects"
WORK = BUILD / "siesta" / "projects"
JAR = Path("build") / "org.example.app.jar"
TIMEOUT = 120
EPOCH = (1980, 1, 1, 0, 0, 0)
SERVICE = "META-INF/services/org.example.Plugin"


class Run:
    """One finished command: exit code and output, line endings as `\\n`."""

    def __init__(self, done: subprocess.CompletedProcess) -> None:
        self.code = done.returncode
        self.out = done.stdout.decode("utf-8", "replace").replace("\r\n", "\n")
        self.err = done.stderr.decode("utf-8", "replace").replace("\r\n", "\n")

    def __str__(self) -> str:
        return f"exit {self.code}\n{self.out}{self.err}"


def env() -> dict[str, str]:
    """`lazyvm` beside the release `siestac` finds the class library through this."""
    return {**os.environ, "LAZYVM_BOOTCLASSPATH": str(DIST / "lazyrt.jar")}


def run(cmd: list[str], cwd: Path) -> Run:
    return Run(subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=TIMEOUT, env=env()))


def make_greet_jar(siestac: Path, app: Path) -> None:
    """lib/greet.jar: the compiled greetlib plus entries the merge must handle."""
    classes = WORK / "greet-classes"
    done = run([str(siestac), "-d", str(classes), str(WORK / "one" / "greetlib" / "greet.sie")], WORK)
    if done.code != 0:
        raise RuntimeError(f"greetlib does not compile: {done}")
    (app / "lib").mkdir(exist_ok=True)
    with zipfile.ZipFile(app / "lib" / "greet.jar", "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(classes.rglob("*.class")):
            z.writestr(zipfile.ZipInfo(f.relative_to(classes).as_posix(), EPOCH), f.read_bytes())
        z.writestr(zipfile.ZipInfo("META-INF/GREET.SF", EPOCH), b"Signature-Version: 1.0\r\n")
        z.writestr(zipfile.ZipInfo(SERVICE, EPOCH), b"greet.Plugin\n")


def check_add(siestac: Path, app: Path) -> str | None:
    done = run([str(siestac), "add", "lib/greet.jar"], app)
    if done.code != 0:
        return f"siestac add failed: {done}"
    data = (app / "lib" / "greet.jar").read_bytes()
    want = f"greet - {len(data)} sha256:{hashlib.sha256(data).hexdigest()} lib/greet.jar"
    lock = (app / "siesta.lock").read_text(encoding="utf-8").splitlines()
    if want not in lock:
        return f"siesta.lock lacks the line hashlib computes:\n  {want}\n  got {lock}"
    return None


def build(siestac: Path, app: Path) -> tuple[bytes | None, str | None]:
    done = run([str(siestac), "build"], app)
    if done.code != 0:
        return None, f"siestac build failed: {done}"
    return (app / JAR).read_bytes(), None


def check_same_bytes(siestac: Path) -> str | None:
    """Two builds, the second from a copy at another path, give the same jar."""
    first, err = build(siestac, WORK / "one" / "app")
    if err:
        return err
    again, err = build(siestac, WORK / "one" / "app")
    if err:
        return err
    shutil.copytree(WORK / "one", WORK / "two", ignore=shutil.ignore_patterns("build"))
    moved, err = build(siestac, WORK / "two" / "app")
    if err:
        return err
    if not first == again == moved:
        return "two builds gave different bytes"
    return None


def check_contents(app: Path) -> str | None:
    """Sorted, timestamp-free, signatures dropped, services joined, res/ and every dependency in."""
    with zipfile.ZipFile(app / JAR) as z:
        names = z.namelist()
        manifest = z.read("META-INF/MANIFEST.MF").decode()
        services = sorted(z.read(SERVICE).decode().split())
        dates = {i.date_time for i in z.infolist()}
        stored = all(i.compress_type == zipfile.ZIP_STORED for i in z.infolist())
    problems = []
    if names[0] != "META-INF/MANIFEST.MF" or names[1:] != sorted(names[1:]):
        problems.append(f"entries out of order: {names}")
    if "Main-Class: Main" not in manifest:
        problems.append(f"manifest: {manifest!r}")
    if services != ["app.Plugin", "greet.Plugin", "shared.Plugin"]:
        problems.append(f"{SERVICE} not joined: {services}")
    for want in ("Main.class", "Words.class", "Text.class", "Greet.class", "notes/hello.txt"):
        if want not in names:
            problems.append(f"{want} missing")
    if "META-INF/GREET.SF" in names:
        problems.append("the signature file was kept")
    if dates != {EPOCH} or not stored:
        problems.append(f"entries not stored at 1980-01-01: {dates}, stored={stored}")
    return "; ".join(problems) or None


def check_run(siestac: Path, vm: Path, java: str | None, app: Path) -> str | None:
    want = (app / "run.out").read_text(encoding="utf-8")
    runs = {
        "siestac run": run([str(siestac), "run", "--", "project"], app),
        "lazyvm -jar": run([str(vm), "-jar", str(JAR), "project"], app),
    }
    if java:
        cp = os.pathsep.join([str(JAR), str(DIST / "lazyrt.jar")])
        runs["the Java 8 oracle"] = run([java, "-Xverify:all", "-cp", cp, "Main", "project"], app)
    bad = [f"{name} printed\n{done}" for name, done in runs.items() if done.code != 0 or done.out != want]
    return "\n".join(bad) or None


def check_tests(siestac: Path, app: Path) -> str | None:
    done = run([str(siestac), "test"], app)
    lines = done.out.splitlines()
    if done.code != 0 or any(f"ok   {t}" not in lines for t in ("words_test", "exits", "res_test")):
        return f"siestac test: {done}"
    return None


def refused(siestac: Path, cwd: Path, args: list[str], *parts: str) -> str | None:
    """None when `siestac args` fails and says every one of `parts`."""
    done = run([str(siestac), *args], cwd)
    if done.code == 0:
        return f"siestac {' '.join(args)} succeeded, but should not"
    missing = [p for p in parts if p not in done.err]
    return f"message lacks {missing}: {done.err}" if missing else None


def check_tampered(siestac: Path, app: Path) -> str | None:
    jar = app / "lib" / "greet.jar"
    good = jar.read_bytes()
    jar.write_bytes(good + b"\0")
    try:
        return refused(siestac, app, ["build"], "`greet`", hashlib.sha256(good).hexdigest(),
                       hashlib.sha256(good + b"\0").hexdigest())
    finally:
        jar.write_bytes(good)


def check_unlocked(siestac: Path, app: Path) -> str | None:
    lock = app / "siesta.lock"
    text = lock.read_bytes()
    lock.unlink()
    try:
        return refused(siestac, app, ["build"], "siestac add lib/greet.jar")
    finally:
        lock.write_bytes(text)


def check_new(siestac: Path) -> str | None:
    if (done := run([str(siestac), "new", "fresh"], WORK)).code != 0:
        return f"siestac new: {done}"
    fresh = WORK / "fresh"
    ran = run([str(siestac), "run"], fresh)
    if ran.code != 0 or ran.out != "Hello, Siesta!\n":
        return f"the new project's run: {ran}"
    tested = run([str(siestac), "test"], fresh)
    return None if tested.code == 0 else f"the new project's test: {tested}"


def check_failing_test(siestac: Path) -> str | None:
    """A test that prints something else than its `.out` fails the command."""
    golden = WORK / "fresh" / "test" / "smoke.out"
    good = golden.read_bytes()
    golden.write_bytes(b"Something else\n")
    try:
        done = run([str(siestac), "test"], WORK / "fresh")
    finally:
        golden.write_bytes(good)
    return None if done.code == 1 and "FAIL smoke" in done.out else f"siestac test: {done}"


def check_add_writes(siestac: Path) -> str | None:
    """`add` of a jar, a directory and a test jar writes real TOML that still builds and tests."""
    fresh = WORK / "fresh"
    shutil.copy(WORK / "one" / "app" / "lib" / "greet.jar", fresh / "greet.jar")
    shutil.copy(WORK / "one" / "app" / "lib" / "greet.jar", fresh / "checks.jar")
    for args in (["greet.jar"], ["../one/shared"], ["--test", "checks.jar"]):
        if (done := run([str(siestac), "add", *args], fresh)).code != 0:
            return f"siestac add {' '.join(args)}: {done}"
    with open(fresh / "siesta.toml", "rb") as f:
        doc = tomllib.load(f)
    want_deps = {"greet": "greet.jar", "org.example.shared": "../one/shared"}
    if doc.get("deps") != want_deps or doc.get("test-deps") != {"checks": "checks.jar"}:
        return f"tomllib reads {doc}"
    lock = (fresh / "siesta.lock").read_text(encoding="utf-8")
    if "\nchecks - " not in lock or "\ngreet - " not in lock or "shared" in lock:
        return f"siesta.lock: {lock}"
    for cmd in ("build", "test"):
        if (done := run([str(siestac), cmd], fresh)).code != 0:
            return f"siestac {cmd} after add: {done}"
    return None


def check_diagnostics(siestac: Path) -> str | None:
    """A compile error in a project prints as `src/<file>:line:col: message`."""
    fresh = WORK / "fresh"
    main = fresh / "src" / "main.sie"
    good = main.read_bytes()
    main.write_text("int x = \"no\";\n", encoding="utf-8")
    try:
        done = run([str(siestac), "build"], fresh)
    finally:
        main.write_bytes(good)
    first = done.err.splitlines()[0] if done.err else ""
    return None if done.code == 1 and first.startswith("src/main.sie:1:") else f"diagnostics: {done}"


def run_all(siestac: Path, vm: Path, java: str | None) -> list[tuple[str, str | None]]:
    """Every check, in order, as (name, problem)."""
    shutil.rmtree(WORK, ignore_errors=True)
    shutil.copytree(TESTS, WORK / "one")
    app = WORK / "one" / "app"
    make_greet_jar(siestac, app)
    checks = [
        ("add locks the jar", lambda: check_add(siestac, app)),
        ("two builds, same bytes", lambda: check_same_bytes(siestac)),
        ("jar contents", lambda: check_contents(app)),
        ("runs", lambda: check_run(siestac, vm, java, app)),
        ("test/", lambda: check_tests(siestac, app)),
        ("tampered jar refused", lambda: check_tampered(siestac, app)),
        ("unlocked jar refused", lambda: check_unlocked(siestac, app)),
        ("cycle refused", lambda: refused(siestac, WORK / "one" / "cycle" / "a", ["build"],
                                          "dependency cycle")),
        ("repositories refused", lambda: refused(siestac, app, ["add", "org.x:y:1.0"], "S17-05")),
        ("two classes of one name refused", lambda: refused(siestac, WORK / "one" / "clash", ["build"],
                                                            "Text.class", "differ")),
        ("adding itself refused", lambda: refused(siestac, app, ["add", "."], "cycle")),
        ("a filter matching no test refused", lambda: refused(siestac, app, ["test", "nomatch"],
                                                              "no test matches")),
        ("new", lambda: check_new(siestac)),
        ("a failing test fails the command", lambda: check_failing_test(siestac)),
        ("add writes siesta.toml", lambda: check_add_writes(siestac)),
        ("compile errors name the file", lambda: check_diagnostics(siestac)),
    ]
    return [(f"projects/{name}", check()) for name, check in checks]
