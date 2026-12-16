# Siesta projects: building and dependencies without Maven

Status: proposal, stage S17 in [`plan-2.md`](plan-2.md). The compiler is
[`siesta.md`](siesta.md) section 9; executables are [`bundle.md`](bundle.md).
Nothing here is decided until the owner confirms it.

Today a Siesta app is built by listing its files to `siestac -o app.jar`,
its dependencies by typing jar paths into `-cp`, and its executable by a
`tools/bundle.py` line that repeats them (the Minicraft line in bundle.md
names four). That is fine for one file and tedious for an app. Maven
solves it with a POM, a lifecycle, plugins, scopes, a resolver and a local
repository; this proposal keeps the three things an app needs and cuts the
rest.

1. One small file says what the project is and what it depends on.
2. One command builds, runs, tests or bundles it, with no configuration.
3. Every dependency is a jar pinned by its SHA-256.

## 1. What is cut, and what replaces it

| Maven | Here | Why |
|---|---|---|
| `pom.xml`, inheritance, profiles, properties | `siesta.toml`: a name, a version and a list | nothing to interpolate, nothing inherited |
| lifecycle phases and plugins | fixed commands; no code runs at build time | building a project you downloaded cannot run its code |
| incremental compilation, a daemon | always a full build | `siestac` compiles the benchmark suite in 15 ms (siesta.md section 10) |
| transitive resolution, conflict mediation, exclusions, ranges, snapshots | a flat list: one exact version per jar, written in the file | the file is the whole class path; nothing is decided by a resolver (open question 2) |
| `~/.m2`, checksum files beside artifacts | a store of jars named by SHA-256, and `siesta.lock` | a jar whose bytes changed is refused, wherever it came from |
| scopes (`compile`, `provided`, `runtime`, `test`, `system`) | `[deps]` and `[test-deps]` | |
| multi-module reactor | a dependency that is a directory | built first, by the same rules |
| `maven-jar`, `shade`, `assembly`, launch4j | `build` writes one jar; `bundle` writes one executable | bundle.md's format |

## 2. A project

```text
notes/
  siesta.toml
  siesta.lock     written by siestac, committed
  src/            *.sie, in package directories if it has packages
  res/            copied into the jar as they are
  test/           one program per file, with an optional .out beside it
  lib/            jars kept in the project
  build/          output; not committed
```

```toml
name = "org.example.notes"     # reverse-DNS; also the LazyOS package name
version = "1.2.0"
main = "src/main.sie"          # the default
vm = "lazyvm-ui"               # the default is lazyvm; used by run and bundle

[deps]
"org.tinylog:tinylog-api" = "2.4.1"    # a key with a colon: a jar from a repository
"org.tinylog:tinylog-impl" = "2.4.1"
shared = "../shared"                    # a directory with its own siesta.toml
legacy = "lib/legacy.jar"               # a jar file

[test-deps]
```

A project with no dependencies needs only `name` and `version`. One with
no `src/main.sie` (and no `main` key) is a library: its jar has no
`Main-Class`; a `main` that is named and missing is an error. `name` and
dependency names are letters, digits, `.`, `_` and `-` (a name becomes
`build/<name>.jar` and a word of a lock line), and `vm` is `lazyvm` or
`lazyvm-ui`, so a project file cannot name another program to start.

**The file format** is a strict subset of TOML: comments, `[section]`,
`key = "string"` with bare or quoted keys, and `key = ["a", "b"]`. Every
value is a string, so there are no numbers, dates, inline tables or
multi-line strings to parse, and anything else is an error that names the
line. Unknown keys and sections are errors too, and a bare key may not
hold a `.` (TOML would read it as a nested table): `"org.example" = ...`
is quoted. It is read by about 450 lines of Rust in `crates/siesta/src/project`
(`toml.rs`, `manifest.rs`), because
`siestac` may not link `toml` or `serde` (siesta.md section 9); it is real
TOML, so Python's `tomllib` and LazyOS's packaging tools read it too. The
parser joins the fuzz target.

## 3. Commands

The commands are added to `siestac`, which already has `run` and `check`,
so there is one tool, one binary on LazyOS and one size budget. With no
file arguments they work on the project of the current directory.

| Command | Does |
|---|---|
| `siestac new <dir>` | writes `siesta.toml`, `src/main.sie`, `src/greeting.sie` (code the test can reach) and `test/smoke.sie` with its `.out` |
| `siestac build` | compiles every `src/**/*.sie`, `main` first, against the locked jars; writes `build/<name>.jar` |
| `siestac run [-- args]` | `build`, then starts `vm` on it |
| `siestac test [filter]` | runs each `test/*.sie` (below) |
| `siestac add <group:name:version \| file.jar \| dir>` | adds a dependency and its lock line (section 4) |
| `siestac deps` | the class path, one line per jar: name, version, size, digest, and what is missing (section 5) |
| `siestac fetch` | downloads the locked jars the store lacks; the only command besides `add` that uses the network |
| `siestac bundle` | `build`, then one executable as bundle.md describes |

- **The jar.** `build/<name>.jar` holds the app's classes, `res/` and the
  classes of every dependency, stored, in sorted order and with no
  timestamps, so the same sources and lock give the same bytes. The first
  entry on the class path wins and signature files are dropped, as
  `tools/bundle.py` already does when it merges jars. Two exceptions are
  needed. `META-INF/services/*` files of the same name are joined, each
  line once, or `ServiceLoader` would see only the first jar's providers.
  And two different classes of one name are an error naming both places:
  an app and a directory dependency that each have a `words.sie` both make
  the class `Words`, and keeping one would fail at run time in the other's
  callers (`module-info.class` and classes under `META-INF/` are exempt).
  Signature files are the ones directly in `META-INF/`. A merged jar holds
  at most 1 GiB, so a small jar that inflates without end is refused. `Main-Class` is
  `main`'s class. It runs with `lazyvm -jar` and on any Java 8 VM.
  `res/notes/a.txt` is the entry `notes/a.txt`: `res/` is the root of the
  jar's resources, as a class path directory would be. A directory
  dependency is built first into its own `build/<name>.jar`, which holds
  its dependencies in turn, and is merged like any jar.
- **Tests.** A test is a `.sie` file with top-level statements. It is
  compiled with every `src` file except `main` (whose statements are the
  app, not a library). So code that tests reach, and anything other files
  use, lives outside `main`; an app whose other files use `main`'s
  top-level variables, as the Writer sample's do, has to move them to
  test it. A test passes if it exits 0 and, where `<name>.out`
  exists, prints exactly that, line endings compared as `\n`.
  `tools/siesta_test.py` judges the repo's own tests the same way. There is
  no test framework. A test's classes go to `build/test/<name>/`, and only
  the root project's `[test-deps]` are used. The VM is given the test's
  classes, the project's `res/` and copies of the checked jars
  (`build/test-deps/`), not the original files. Output is compared as
  bytes. A filter that
  matches no test is an error.
- **Bundling** moves the writer of bundle.md's trailer from
  `tools/bundle.py` and `tools/pe.py` (340 lines of Python, icon and
  `--gui` edits of the executable included) into `crates/classfile`, as a
  `bundle` module beside its jar reader and writer, so a user outside this
  repo, and a LazyOS machine with no Python, can make an executable.
  `classfile` is the one crate `siestac` may depend on; the launcher's
  reader takes the trailer's constants from it, and since `lazyvm` never
  calls the writer it should not grow, which `tools/size.py` will show.
  `tools/bundle.py` then calls `siestac bundle`, so there is still one
  writer. To check first: that the `miniz_oxide` build `classfile` links
  can deflate at level 9 without a new feature.
- **LazyOS packages.** A `.lzp` is written by LazyOS's packager
  (`tools/lazyvm/package.py`, S10-05, not done yet). `name`, `version` and
  the built jar are what it needs; `siestac` does not write `.lzp` itself.
- **Not built:** Java sources. A project that has some builds them with a
  Java compiler into a jar and names it in `[deps]`.

## 4. Dependencies

`siesta.lock` has one line per jar, written by `add` and never by `build`;
a directory dependency has none, since its jar is built from its sources
and its own jars are checked against its own lock. `add` on a jar already
listed writes its line again, which is how a jar that changed on purpose
is pinned anew; `add --test` adds to `[test-deps]`. The path or URL is
the rest of the line, so it may hold spaces; lines starting with `#` are
comments (the sizes and digests below are made up):

```text
org.tinylog:tinylog-api 2.4.1 71234 sha256:9f2c... https://repo1.maven.org/maven2/org/tinylog/tinylog-api/2.4.1/tinylog-api-2.4.1.jar
legacy - 18022 sha256:41aa... lib/legacy.jar
```

- **The store** holds each repository jar once per user, as
  `<sha256>.jar`: under `%LOCALAPPDATA%\LazyVM\jars` on Windows, beside the
  `bundles` directory of bundle.md, and a `libs/fhs` path on LazyOS. There is nothing to corrupt and nothing to clean: a file whose
  digest is not its name is deleted and fetched again.
- **Every build checks every jar** against its lock line before the jar
  reaches a class path. A mismatch is an error naming the jar and both
  digests. A dependency in `siesta.toml` with no lock line, or whose lock
  line names another path, is an error that says to run `siestac add`.
- **Repositories** are named by `repos = ["https://..."]`, with the public
  Maven repository as the default, and are laid out as
  `group/with/slashes/name/version/name-version.jar`. Only `https` is
  accepted.
- **The transport is not trusted, and is not in `siestac`.** TLS in Rust
  would break the 2,000,000-byte budget and add a second TLS client beside
  S15-04's. `siestac` instead compiles a twenty-line Siesta program it
  carries as text and runs it on `lazyvm`; that program downloads one URL
  to a file with `lazy.net.Http` (S15-05). `siestac` then checks the size
  and digest itself. So fetching needs S15-04 and S15-05, which are not
  done; until then `add` takes jar files only (section 7). Both sit on
  `lazy.net.Connection` (S7) and need none of `java.net`, channels or
  `HttpURLConnection`, so they can come before the rest of S15
  (decisions.md D16 has the measured cost).
- **First use.** `add` records the digest of what it downloaded over TLS.
  `add --sha256 <hex>` pins a digest obtained elsewhere instead.
- **SHA-256** is written in `crates/siesta` from FIPS 180-4, about 100
  lines checked against the standard's test vectors, because siesta.md
  section 9 allows `siestac` no dependency beyond `classfile`. The `sha2`
  crate is the alternative (open question 3).
- **Input is hostile.** A jar, a lock line, a `siesta.toml` and a response
  of any size or shape are errors, never panics; a download is cut off at
  a fixed size limit.
- **On LazyOS** fetching needs a network grant, which an app package does
  not have; `siestac` there is a developer tool (LazyOS `packages.md`), and
  the grant and the store's path are a LazyOS-side item (LOS-05).

## 5. What LazyVM adds that Maven cannot

A jar that compiles may still fail at start on LazyVM, because the class
library is not complete: [`languages.md`](languages.md) records Groovy
stopping on `java.util.EventListener` and coroutines on `ThreadLocal`.
`siestac` already reads every class file on the class path, so `add` and
`deps` report, per jar, the classes it refers to that neither `lazyrt` nor
another dependency provides (the output below is illustrative):

```text
org.tinylog:tinylog-impl 2.4.1: 3 classes LazyVM does not have
  java/sql/DriverManager (from org/tinylog/writers/JdbcWriter)
  ...
```

It is a report, not an error: a reference in code that never runs is
harmless. It turns "fails at start with `NoClassDefFoundError`" into
something seen when the dependency is added.

## 6. Size and cost

Estimates; nothing is written yet.

| Part | Lines of Rust |
|---|---|
| `siesta.toml` and `siesta.lock` readers and writers | 300 |
| the store, SHA-256, lock checking | 300 |
| `new`, `build`, `run`, `test` over the existing `compile` | 350 |
| `add`, `deps`, the missing-class report | 250 |
| the bundle writer with its icon and `--gui` edits, moved from Python | 450 |
| `fetch` and the embedded download program | 80 |

About 1,700 lines, against 13,000 in `crates/siesta` today. `siestac`
has to stay under 2,000,000 bytes with all of it
(`python tools/size.py --siestac`). That is a requirement, not a
measurement: a release `siestac` at `733c5ea` is 1,500,672 bytes on
Windows, and the musl build the budget is about was not measured for this
note. If it does not fit, `bundle` moves out first. Nothing is meant to be
added to `lazyvm` or `lazyrt`, so D14 should be untouched.

## 7. Order of work

1. **Projects, no network** (S17-01, S17-02): the file, `new`, `build`,
   `run`, `test`, and dependencies that are directories or jar files, with
   the lock and the digest check. This already replaces the Minicraft
   command line and needs nothing that is not done.
2. **Bundling in Rust** (S17-03).
3. **The missing-class report** (S17-04).
4. **Repositories** (S17-05), once S15-04 (TLS) and S15-05
   (`lazy.net.Http`) are done; the rest of S15 is not needed.

## 8. Considered and left out

| Idea | Why not |
|---|---|
| a `build.sie` script that runs (Gradle's way) | building would execute project code, need the VM, and need an API to keep stable |
| a build file in Siesta syntax that is parsed and not run (as LazyRAD's view file is) | it looks like code, so people write `if` in it; data should look like data |
| a separate tool with its own name | a second binary on LazyOS that contains the compiler again, and a second way to run a program |
| reading POMs for transitive dependencies | needs an XML reader, parent POMs, properties and managed versions: perhaps 600 lines, and it is where Maven's complexity lives. Open question 2 |
| publishing to a repository | no one to publish to yet |

## 9. Open questions for the owner

1. Commands inside `siestac` (proposed), or a separate tool with a
   friendlier name?
2. A flat dependency list means the user adds each jar a library needs.
   Accept that, or pay for `add --deep`, which would read POMs once and
   write the full flat list into `siesta.toml` (the build would still
   resolve nothing)?
3. SHA-256 written in the crate (proposed), or the `sha2` crate? The crate
   is the usual advice for a hash, but it is `siestac`'s first dependency
   beyond `classfile`, brings several crates that each need a
   `THIRD_PARTY.md` row, and changes siesta.md section 9.
4. Fetching through a Siesta program on `lazyvm` ties repositories to
   S15-04 and S15-05, two items rather than the whole stage. Accept the
   wait, or allow a system downloader (`curl`, LazyOS's `fetch`) in the
   meantime, given that the digest check does not depend on the transport?
5. Should `tools/bundle.py` remain as a caller of the Rust writer, or go?
