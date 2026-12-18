# LazyVM plan, part 2: S8-S17 and LazyOS items

Continues [`plan.md`](plan.md), which has the work-item format, the status
table and S0-S7. The same rules apply ([`../AGENTS.md`](../AGENTS.md)).

## S8. Verifier and hardening

Goal: LazyVM is safe to run class files it did not build. This stage is
required before S10's packages can install third-party jars and before S12-S13 run existing apps.
The design, and where the oracle and the JVMS differ, is [`design/verifier.md`](design/verifier.md).
Class files below version 50 are not type-checked (D1), so the goal holds from version 50 up.

- [x] S8-01 Structural checks (JVMS 4.8): code length, branch targets,
      exception ranges, constant-pool types per opcode, and access flags.
      Check: `cargo test -p vm verify::structural` with hand-made bad class files.
- [x] S8-02 Type-checking verifier (JVMS 4.10.1) driven by `StackMapTable`,
      including `uninitializedThis`, subroutine-free code only, and the
      protected-access check. On failure it throws `VerifyError` with the
      method, offset and reason.
      Check: every class in `lazyrt.jar` and all tests verify; `tests/verify/bad/*` (one class per rule) all rejected.
- [x] S8-03 Fuzzing: `cargo fuzz` targets for the parser and the verifier, plus
      a 1 h run in CI weekly.
      Check: 10 minutes of each target locally with no crash; the corpus is checked in.
- [x] S8-04 Limits: stack depth (`StackOverflowError`), heap, class count and
      a per-method code size, all configurable and surfaced as errors, never
      aborts.
      Check: `tests/java/s8/DeepRecursion`, `HugeArray`.

Gate: `tools/test.py` with `-Xverify:all` (the default from now on) passes on both platforms.

## S11. Streams, `java.time`, logging, JDWP

Goal: the library items real apps use, a debugger, and the interpreter's
speed, before `lazy.ui` and LazyOS packaging.

S11 runs right after S8, ahead of S9 and S10, and keeps its number. By
then S4, S6 and S8 have finished the interpreter, so S11-05 tunes the
final one. Checks the verifier has proven may be dropped only where
verification cannot be turned off; malformed code is still an error,
never a panic.

- [x] S11-01 `java.util.stream`: all stream types and collectors, sequential
      only (`parallel()` is accepted and ignored).
      Check: `tests/java/stream/*`.
- [x] S11-02 minimal `java.time` for Minicraft (`LocalDateTime`, `Month`,
      `DateTimeFormatter.ofPattern` with the letters `y u M d H m s S a A`; [`decisions.md`](decisions.md) D6,
      `docs/design/time.md`) and the `%t` conversions of `Formatter`.
      Check: `tests/java/time/*` (`now()` only in a test whose output does not depend on the clock).
- [x] S11-03 `java.util.logging` minimal.
      Check: `tests/java/util/Logging`.
- [ ] S11-04 JDWP over a socket (`-agentlib:jdwp=transport=dt_socket,…`):
      breakpoints, stepping, stack frames, locals, and evaluate-free variable
      views, enough for IntelliJ's debugger.
      Check: `tools/jdwp_smoke.py` (a scripted JDWP client); owner check from IntelliJ recorded in the PR.
      Needs: S7-01 (its socket layer carries the JDWP connection).
      State: agent and `tools/jdwp_smoke.py` pass on Windows and inside LazyOS (`--lazyos`, the VM
      dials the host at 10.0.2.2) (`docs/design/jdwp.md`). Open: the owner's IntelliJ check.
- [x] S11-05 Performance pass: a benchmark suite (`bench/`) and quickening or
      inline caches only if a benchmark proves a 20% win. The suite is our
      own code, shaped like what games run: a sprite blit loop, a noise and
      flood-fill kernel like world generation, calls and field access, and
      `String` case mapping. Case mapping gets an ASCII fast path that also
      covers the `Locale` overloads (every locale but tr, az and lt), since
      games call it every tick. The Minicraft Plus port (GPL-3.0,
      `va1erian/minicraft-plus-revived-lz`, branch `lazyvm-port`) is an
      outside measure the owner runs with its `lazyvm/scripts/*.keys` and
      `-Dminicraft.lazyvm.stats=true`; no game code or game numbers go into
      the repo. Its frame time includes the port's own drawing loops and
      `lazy.gfx`, so its frame rate is not the interpreter's alone.
      Files: `bench/`, `tools/bench.py`, `crates/vm/src/interp`,
      `java/lazyrt/src/java/lang/StringCase.java`.
      Check: `tools/bench.py` before and after on both platforms, in the PR;
      `tests/java/lang/CaseMapping` and `StringCaseLocale`, with ASCII
      strings under tr, az and lt added and blessed.
- [x] S11-06 Performance pass 2, led by a profile. S11-05 chose its changes
      by reading the code; this pass measures first. Parts 1 and 2 are
      tools, kept on their own Checks. Each change in parts 3 and 4 is kept
      only if `tools/bench.py` shows a 20% win on the benchmark it targets
      and no regression elsewhere ([`decisions.md`](decisions.md) D5).
      1. A sampling profiler: `crates/vm/src/prof.rs` and every hook it
         needs in the interpreter, all behind `cfg(feature = "prof")` of the
         `vm` crate, which no default build turns on
         (`cargo build --release -p launcher --features vm/prof`). A sampler
         thread records the running Java method and whether the thread is
         in the fast loop, the full `step`, a native or the collector, and
         counts the instructions that leave the fast loop.
         `LAZYVM_PROF=<file>` writes the report at exit. Windows' own samplers
         (xperf, WPR) need an elevated shell, which agents do not have.
      2. Benchmarks shaped like a game tick, our own code, in their own first
         commit so the baseline is recorded with them: virtual and interface
         calls over a list of small objects, `ArrayList` and `HashMap`
         iteration with boxing, short-lived allocation (so the collector
         shows), and a `float` noise kernel next to `numeric`'s `double` one.
      3. Interpreter changes in the order the `prof` report of the suite
         ranks them. A prototype profile (hand instrumentation of `54de4ed`,
         not in the repo) suggests this order: `numeric` runs 93% of its
         instructions in `step`, and `calls` and `worldgen` leave the fast
         loop every 3 to 7 instructions, mostly at invokes, returns and `ldc`.
         a. The fast loop for `long`, `float` and `double`: loads, stores,
            arithmetic, conversions, `lcmp`/`fcmp*`/`dcmp*`, and `ldc`,
            `ldc_w` and `ldc2_w` of an already resolved numeric constant.
         b. Invokes and returns without leaving the fast loop, only for a
            resolved, non-native, non-`synchronized` target whose class is
            initialised; anything else falls back to `step`. A cheaper frame
            push and pop (no `Arc<Code>` clone, arguments moved once). This
            breaks the `fast.rs` header's promise that the loop never
            allocates or calls, so the header is rewritten, the rule that a
            failing instruction changes no state is kept, the checks `step`
            makes (`StackOverflowError` among them) are kept, and
            `tools/fastloop_test.py` gains invoke and return cases.
         c. A per-call-site cache for `invokevirtual` and `invokeinterface`
            (resolved method, last receiver class and its target), so a hit
            does no `select_cache` lookup and no pool tag read. It keeps
            `op_invoke`'s receiver checks and stays right as classes load.
         `fast.rs` is split (for example `fast_wide.rs`, `fast_invoke.rs`)
         to keep every file under 500 lines.
      4. Library costs the profile shows in game-shaped code, as their own
         commits: `HashMap` views that call a lambda per element
         (`HashViews`), and `String.split` on one literal character, which
         gets a plain path past `Pattern` (no regex engine code is added).
      Not in this item: dropping checks the verifier has proven. It needs
      the rule at the top of S11 changed for `-Xverify:none` (an owner
      decision, for example sending unverified code down the checked path).
      The Minicraft Plus port stays an outside measure, as in S11-05: the
      owner's world-generation time and walking ms/tick go in the PR, never
      in the repo.
      Files: `crates/vm/Cargo.toml`, `crates/vm/src/lib.rs`,
      `crates/vm/src/prof.rs`, `crates/vm/src/interp`,
      `crates/vm/src/class/resolve.rs`, `bench/`, `tools/bench.py`,
      `tools/fastloop_test.py`, `java/lazyrt/src/java/util/HashViews.java`,
      `java/lazyrt/src/java/lang/String.java`.
      Check: `tools/bench.py` on both platforms against a baseline recorded
      at the part 2 commit, in the PR; a `prof` report of the suite before
      and after part 3; the release binary built without the feature holds
      no `prof` symbol, and `python tools/size.py` passes for the Windows and
      musl binaries (D14); `tests/java/lang/StringSplit` (one literal
      character, an escaped metacharacter, limits, leading and trailing
      empty strings) and a `HashMap` view iteration test, blessed on the
      oracle; `tools/test.py`, `tools/fastloop_test.py` and
      `tools/lazyos_test.py` pass.

- [x] S11-07 A baseline JIT for x86-64, Windows and LazyOS ([`decisions.md`](decisions.md)
      D5, revised): a verified method that runs often is compiled, one
      template per instruction, to code that works on the interpreter's frame
      (locals and operand stack stay Values where the interpreter keeps them),
      so the collector, exceptions, the debugger and thread switches are
      unchanged. Constants, locals, arithmetic of every kind, conversions,
      compares, branches, fields, statics, array elements, type checks and
      allocation run inline or through small Rust helpers (allocation only
      when no collection is due: helpers never collect); anything else
      leaves for the interpreter with the frame as it would have left it,
      and the next instruction enters compiled code again. Loops poll the
      safepoint. The stack's shape at each pc comes from a dataflow pass;
      any doubt leaves the method interpreted. Calls and returns between
      compiled methods stay in compiled code (`run.rs`, `call.rs`: a record
      per call site, a two-way call cache, a return going straight to the
      caller's code). Small resolved calls are inlined, up to three deep,
      on a scratch area; an exit inside builds the frames they stand for
      (deoptimisation), and a method whose inlined code keeps exiting is
      compiled again. A generational collector (sticky mark bits, a write
      barrier in `Heap::get_mut`) keeps the many short-lived objects cheap.
      `unsafe` for executable memory, entering compiled code and the helpers
      lives in `crates/vm/src/jit`, each block with its `// SAFETY:`.
      `-Xjit:off|all|<runs>` (or `LAZYVM_JIT`) picks the policy.
      Files: `crates/vm/src/jit/*`, `crates/vm/src/heap/{mod,gen}.rs`,
      `crates/vm/src/gc.rs`, `crates/vm/src/interp/{fast,frame,mod}.rs`,
      `crates/vm/src/value.rs` (`repr(u32)`), `crates/vm/Cargo.toml`
      (`windows-sys`, `libc`, already in the tree).
      Check: `LAZYVM_JIT=all python tools/test.py` (every verified method
      compiled at its first run), `LAZYVM_JIT=2` (inlining at once, with
      call sites resolved), `tools/lazyos_test.py --jit-all`, and the plain
      runs; `tests/java/lang/{JitEdges,JitInline,JitTypes}`;
      `LAZYVM_JIT=all` fastloop, verify and jdwp gates; `tools/bench.py`
      before and after on both platforms.

Gate: `tools/test.py` passes on both platforms, and `tools/bench.py` shows
no regression against the S8 baseline.

## S9. `lazy.ui` on xui

Goal: a Java app with a real window on Windows, then on LazyOS, with no AWT or Swing.

- [x] S9-00 (prototype, ahead of the stage) `lazy.gfx`: pixel windows for
      games, with a program-owned loop, polled input and PNG decoding
      ([`gfx.md`](gfx.md)). Windows host on winit + softbuffer, plus a
      headless backend; the LazyOS host waits for S9-04. First user: a
      Minicraft Plus port kept outside this repo (GPL-3.0).
      Check: `tools/test.py --filter gfx` on Windows and
      `tools/lazyos_test.py --filter gfx` on LazyOS (both headless); on
      Windows, a demo window screenshot showing the scaled frame.
- [x] S9-00b (prototype, ahead of the stage) `lazy.gfx.Surface`: native
      drawing on an `int[]` (clear, fill, rect, line, blit with flips, alpha
      test, key and solid colours, and a masked blend), so that a game's
      sprites cost one call each instead of a pixel loop in the interpreter
      ([`gfx.md`](gfx.md), "Drawing"). Plain Rust in `crates/gfx/src/raster.rs`,
      no new dependency.
      Check: `cargo test -p gfx raster` (fills, masks and blits against
      pixel-by-pixel references, blending against floating-point
      source-over, lines against the classic Bresenham loop);
      `tools/test.py --filter gfx` on Windows and `tools/lazyos_test.py
      --filter gfx` on LazyOS, where `SurfaceDraw`'s pixels are worked out by
      hand from the rules; the Minicraft Plus port drawn through `Surface`
      on Windows, its frames compared with the pixel-loop version and its
      frame times recorded in the PR (the port stays outside this repo).
- [x] S9-01 Design note [`docs/ui.md`](ui.md): read the xui README and
      `xui-core` at LazyOS's pinned rev, then map its update model, widget
      set, layout and theming onto a Java API. The owner chose xui's own
      retained model (build once, change widgets directly, one upcall per
      message) over a re-rendering `render()`. The note lists the xui gaps
      found so far ("xui rehauled", [`decisions.md`](decisions.md) D4); each
      is filed as an issue on the xui repo once code confirms it (the S9-02
      spike confirmed five; [`ui.md`](ui.md), "xui gaps").
      Check: the note is reviewed by the owner before S9-02 starts.
- [x] S9-02s (spike, ahead of S9-02) `samples/counter` as a Windows
      executable, to measure size and speed ([`ui.md`](ui.md), "Spike
      results"): `crates/xui-bind` (op list, widget table, loop, headless
      host), `crates/lazyvm-win` (the winit host), `crates/natives-ui`, the
      VM lent to callbacks (`vm::interp::lend`), and `lazy.ui`'s `Ui`,
      `Window`, `Layout`, `Label` and `Button`. `lazy.ui` ships as a second
      binary, `lazyvm-ui` (`crates/launcher-ui`); `lazyvm` links no xui. On
      Windows the VM runs on the main thread and `opengl32.dll` is
      delay-loaded (ui.md gaps 6 and 7).
      Check: `samples/counter` headless with 1000 scripted clicks and
      `-Dlazy.ui.stats=true` (one upcall per click); a real window driven
      from outside (clicks, hovers, resizes, zero upcalls for the last two),
      with screenshots; `tools/size.py` for both binaries on Windows and
      musl; all figures reproduced by an independent run (PR #27).
- [x] S9-02 Finish the binding on the spike: `set0`/`get0`, `Panel` and
      `Panel.set` with generation-tagged ids, the `lazy.gfx` exclusivity
      check, `lazy.internal.ui.Headless` (scripted input and a manual clock)
      in place of the spike's `-Dlazy.ui.clicks`, and the `THIRD_PARTY.md`
      rows for xui's tree curated.
      Check: `tests/java/lazy/ui/Counter` headless on both platforms, comparing a
      pixel checksum golden; `tests/java/lazy/ui/IdleCost` (hover and scroll a
      hundred times, zero upcalls); `tests/java/lazy/ui/StaleId` (a message queued
      for a widget a `Panel.set` destroyed does not fire its successor); `tests/java/lazy/ui/CallbackThrows`
      (`Ui.run` rethrows, the program exits nonzero, no dialog headless);
      `tools/size.py` for `lazyvm` and `lazyvm-ui`, in the PR.
      Done with S9-03 to S9-06 ([`ui.md`](ui.md), "As built"): the goldens of
      `tests/java/lazy/ui` (`NEEDS: ui`, run on `lazyvm-ui`) pass unchanged on
      Windows and inside LazyOS. `lazyvm-ui` has its own 6,000,000 B budget
      (D14): 72 % on Windows, 78 % on LazyOS ([`ui-writer.md`](ui-writer.md),
      "Size").
- [x] S9-03 Windows window host via the xui `winit-backend` in
      `crates/lazyvm-win` (from the spike, which also moved the VM to the
      main thread and delay-loads `opengl32.dll`): DPI, resize, close, the
      clipboard and the uncaught-exception message box ([`ui.md`](ui.md),
      "When a callback throws"). The message box is one `unsafe` call to
      `MessageBoxW` in `crates/lazyvm-win`, with a `// SAFETY:` comment
      (shared rule 4).
      Check: `samples/counter` runs on Windows under `lazyvm-ui`; `tools/ui_shot.py` captures a screenshot and checks non-blank pixels;
      a sample whose callback throws and does not catch it shows the error
      message box (screenshot in the PR), and one that catches it shows none;
      `tools/ui_shot.py --resize 100` resizes the window from outside and the
      `-Dlazy.ui.stats=true` line shows zero upcalls; `tools/size.py --exe` on `lazyvm-ui`, in the PR.
      Done: `samples/gallery throw` shows the box, `catch` exits 0 with none;
      100 resizes made no upcall (the one upcall is the close button).
- [x] S9-04 LazyOS window host for the musl `lazyvm-ui`, via xuid
      (`xui-app`'s `LazyOSBackend`, from `crates/lazyvm-lazyos`, the font
      registered from a system file: [`ui.md`](ui.md), "Size"), with input
      routing and the trace markers
      `LAZYVM:UI:UP:PASS`.
      Needs: LOS-02.
      Check: LazyOS `tools/screenshot/qemu_shot.py` on the `--lazyvm-ui` demo plus `pngstats.py --min-nonblack 0.01`.
      Done as `crates/lazyvm-lazyos` (`tools/lazyos_ui.py`) with LOS-02's
      `abi = "lazyvm"` packages: LazyOS's `xui_writerj.json` and
      `xui_notesj.json` sessions (`qemu_session.py`, `pngstats.py`) stand in
      for a `--lazyvm-ui` demo switch. The uncaught-exception report is a
      serial line there until S10 can send a notification.
- [x] S9-05 Widget coverage: the xui widgets apps need (labels, buttons, text
      fields, lists, scroll, tabs, menus, dialogs, `Canvas` with a recorded
      `Drawing`, timers, secondary windows), each with a headless golden;
      timers run on the headless driver's clock. Modal dialogs and secondary
      windows are checked on the Windows host until xui's offscreen backend
      can run them ([`ui.md`](ui.md), gap 5).
      Check: `tests/java/lazy/ui/*` headless goldens; dialog and secondary-window
      screenshots on Windows, in the PR.
- [x] S9-06 `Ui.executor()`: other threads hand work to the UI thread
      (a Java-side queue; only a payload-free wake crosses xui's `Proxy`), and
      every other `lazy.ui` call off the UI thread
      throws `IllegalStateException` ([`ui.md`](ui.md), "Threads").
      Needs: S6-01, S6-06.
      Check: `tests/java/lazy/ui/Executor` headless (a worker thread submits 100
      label updates; the label's final text and the 100 runs, in order, are
      the golden), and `samples/counter` with a worker thread on Windows.

Gate: `samples/notes` (a small notes app with a list, an editor and file
save, using `lazy.async` for I/O) runs on Windows and LazyOS with screenshots
in the PR. Passed: the I/O runs on a worker executor and comes back through
`Ui.executor()` (`CompletableFuture`; `lazy.async.Loop` has no file I/O of its
own). LazyWriter was ported too ([`ui-writer.md`](ui-writer.md)).

## S10. Messenger and LazyOS integration

Goal: Java and Siesta apps are first-class LazyOS apps. They consume and
publish Messenger services and topics through types generated from the IDL,
with `CompletionStage` replies that Siesta `await`s, are packaged as `.lzp`,
and can be launched from the GUI. The design is [`msg.md`](msg.md) (second
draft, after LazyOS's client API plan), accepted by the owner on 2026-11-13
in place of D8's annotation sketch. Every `lazy.msg` test has a Java and a Siesta
form (`tests/java/lazy/msg/`, `tests/siesta/msg/`), and "both" is Windows
against the loopback broker and LazyOS against real services.

Status (2026-11-13): S10-01's generator is built in the LazyOS worktree
(`midlc.py --java`, `conformance_java.py`, `test_midlc_java.py`); every LazyOS
`.midl` generates classes that javac compiles against `lazyrt`, and the
corpus test passes on LazyVM (two object samples skipped). `lazy-api.jar` and
the `siestac check` of it are not done. The runtime of S10-02, S10-03 and
S10-06 is built over the loopback broker only: `tests/java/lazy/msg`
(`EchoCall`, `Errors`, `Shapes`, `Events`, `Topics`) and
`tests/siesta/msg/MsgDemo` pass on Windows. Status (2026-11-14): S10-02 and S10-06 done.
Topics reach `messengerd`'s broker from `crates/lazyvm-lazyos/src/topics.rs`;
LazyOS's `lazyvm` test fixture now starts `messengerd`, since it replaces
`init`. Topics through the broker were checked only from a process run as root
by that fixture; an app's grants are S10-05's.
The label spike passed (msg.md section 7: the label reaches the VM's threads,
nothing to change in LazyOS), and LazyOS's `lazyvm-ui` carries the transport
for calling and serving (`crates/lazyvm-lazyos`, `platform::messenger`):
`EchoCall` and `Errors` pass inside LazyOS under `tools/lazyos_test.py --msg`.
Not done: channel objects on LazyOS, the cross-language `ServeEcho`,
`LateReply`, closing registrations with `Ui.run`, and the other LazyOS checks. The generated test classes live in
`tests/msg/gen` (with the tests' own `tests/msg/demo.midl`), refreshed by
`tools/msg_gen.py --lazyos <checkout>`.

- [x] S10-01 `midlc --java` (LazyOS repo, LOS-03): per interface, the client
      interface with `connect()` and `within(ms)`, `XxxServer`, the events
      type, `XxxError` and `XxxException`, structs, enums, argument and
      reply classes, topic accessors and the codec, from `service`,
      `errors`, `deadline`, `retry`, `scope` and `event` (msg.md section 3);
      `lazy-api.jar` built from `idl/`. Generated sources for the test IDLs
      are checked in under `tests/msg/gen/` with a `--check` gate, so CI
      needs no LazyOS checkout.
      Check: LazyOS `tools/midlc/test_midlc_java.py`; `tests/java/lazy/msg/Conformance`
      encodes and decodes every vector of LazyOS `idl/conformance/valid` to the
      corpus bytes; `siestac check` compiles a file importing every generated
      package of `lazy-api.jar` with no diagnostic.
      Done (2026-12-09): `tools/lazy_api.py --lazyos <checkout>` generates
      every `.midl` of LazyOS's `idl/` in one run (38 files, 414 classes in
      53 packages), keeps runtime types out of their signatures
      (`check_rules.leaks`), compiles them against lazyrt.jar into
      `dist/lazy-api.jar` (713,349 bytes) and runs `siestac check` on a
      file that imports every package and names every class: clean. LazyOS
      builds no Java, so the jar is LazyVM's to build from a LazyOS
      checkout; methods and structs that carry shared memory (`Buffer`,
      `Ring`: webd views, input state, NIC rings, the clipboard's buffer
      path) are left out of the classes.
- [x] S10-02 Calling (msg.md sections 2, 4 and 7): first the label spike
      (the reactor thread resolves, calls and subscribes from a labelled app
      on LazyOS); then the transport seam in `crates/platform`, its LazyOS
      implementation in `crates/lazyvm-lazyos` with the park as LazyOS's one
      `wait` ([`async.md`](async.md)), the loopback broker, `connect`,
      deadlines from the IDL, `within`, the resend and reconnect policy,
      cancellation, and `MessengerException` with the generated subclasses.
      Check: `EchoCall` (reply, deadline, peer death then reconnect, a
      `retry=safe` resend, cancel), `Errors` (a declared code caught by its
      subclass, an errno, a bad reply), both; `EchoCall` against
      `os.lazy.echo` on LazyOS.
      Needs: S10-01.
      Done (2026-11-14): both pass on Windows (loopback) and inside LazyOS
      (`lazyos_test.py --msg`, on the kernel's registry). No LazyOS image
      serves `os.lazy.echo` itself, so `EchoCall` there calls the
      `os.lazy.echo` it registers in the kernel. Serving landed here too, as
      `EchoCall` serves; S10-03 keeps channel objects, `Caller` checks and
      `Ui.run`.
- [x] S10-03 Serving and callbacks (msg.md section 5): `publish`, `Caller`,
      dispatch with LazyOS's errnos, faults, replies that come later,
      `Channel<I>` as events objects on both sides, `Listeners` and the
      listeners' `stopListening`/`whenStopped`, and stopping published
      services with `Ui.run` and the program.
      Check: `ServeEcho` (a Siesta client of a Java service and a Java client
      of a Siesta service), `LateReply`, `Events` (a listener, a peer that
      goes away), `Faults`, both; on LazyOS a second process calls an
      `app.test.echo` the first serves. Amended by the owner (2026-12-09):
      on LazyOS `Toasts` stands in for `Events`, since only interfaces
      LazyOS declares may carry a channel there.
      Needs: S10-02.
      Done (2026-12-09): all built. On Windows every `lazy.msg` test
      passes. In LazyOS `ServeEcho`, `LateReply`, `Faults`, `UiServe` and
      `Toasts` pass. `Events` cannot run there: its `.midl` is an app's, and
      the kernel lets only LazyOS's own interfaces carry a channel, so
      `Toasts` (the same cases over `os.lazy.notify`) stands in for it, as
      the owner accepted. The two-process run is
      `TwoProcesses` (`NEEDS: lazyos-msg`, `BESIDE: serve`): LazyOS's
      fixture starts the serving process in the background (a command line
      ending in `&`) and the client calls its `app.test.echo`; both
      outputs are judged, 11/11 in LazyOS.
      The API was made smaller on the owner's request (2026-12-09): `publish`
      returns a `Published`; `Peer`, `Registration`, `Buffer` and `Caller`'s
      constructor left the API; `tools/check_rules.py` keeps `lazy.internal`
      types out of every author-facing signature.
- [x] S10-04 `lazy.os`: well-known paths, notifications (`os.lazy.notify.v1`
      through the generated client), the clipboard, `mimed` open-with, and
      `Trace.pass`.
      Check: `tests/java/lazy/os/*` on LazyOS.
      Needs: S10-02 (S10-03 for notification events).
      Done (2026-12-13): `Local` and `Services` pass inside LazyOS, and the
      gate's apps use notifications, `Trace.pass` and the paths on the
      desktop. Opening a file with another app goes through `mimed`.
- [x] S10-05 Packaging (LazyOS repo, LOS-04): the `LAZYOS_LAZYVM` build
      switch, a core package carrying `lazyvm`, `lazyrt.jar` and
      `lazy-api.jar`, a `.jar` MIME type that opens with LazyVM, and
      `tools/lazyvm/package.py --jar app.jar --out app.lzp`, which writes the
      manifest's service and topic grants from the jar's references to
      generated classes (msg.md section 8). The app is launchable from
      `run_demo.py` and from the GUI launcher, as LazyOS's AGENTS.md requires.
      Check: LazyOS `run_demo.py --lazyvm` boots and launches `samples/notes`
      from the launcher, with a screenshot; a `package.py` test finds the grants
      of a Java and a Siesta jar; the PR reports `lazy-api.jar`'s size.
      Done (2026-12-13), with these deviations: the runtime (`lazyvm`,
      `lazyvm-ui`, `lazyrt.jar`, `lazy-api.jar`) is staged into the image's
      `/system/lazyvm` by `LAZYOS_LAZYVM` rather than shipped as a package,
      since every app needs it and none may replace it; and `.jar` files open
      with a runner package, `os.lazy.jarrun` ("Run with LazyVM"), whose jar
      says `LazyVM-Run: argument`, so `lazyvm-ui` runs the opened jar under
      the runner's label with only a window, the pointer and the keyboard.
      Evidence: LazyOS's `tools/screenshot/examples/lazyvm_s10.json` session
      launches Notes from the start menu and opens a `.jar` through `mimed`
      (screenshots read); LazyOS's `tools/lazyvm/test_package.py` and
      LazyVM's `tools/package_test.py` find the grants of Java and Siesta
      jars; the GUI launcher's LazyVM switch is LOS-02's
      (`test_catalog_lazyvm.py`). `lazy-api.jar` is 726,847 bytes.
- [x] S10-06 Topics (msg.md section 6): `Topic`, `TopicFilter`, `subscribe`
      on the broker's doorbell, `publish`, retained values, QoS, decode
      failures skipped, closing with `Ui.run`.
      Check: `Topics` (retained first, `latest` against `buffered`, a filter
      with `null` placeholders, a bad payload), `UiTopics` (a handler on the UI
      thread, closed by `Ui.run`), both.
      Needs: S10-02.
      Done (2026-11-14): both pass on Windows (loopback) and inside LazyOS
      (`lazyos_test.py --msg`, through `messengerd`). The reactor parks on a
      subscription's doorbell while Java waits for its next event and pulls
      one event per wait; every subscription is `buffered` at the broker and
      `lazy.msg` applies `latest` per topic itself (msg.md section 6). A UI
      thread's subscriptions are owned by its home (`lazy.internal.Homes`)
      and end when `Ui.run` returns.
- [ ] S10-07 Siesta apps on Messenger: `siestac` and `lazyvm` put
      `lazy-api.jar` on the class path where it is installed;
      `samples/siesta/echo` (a service and its client) and the Messenger
      parts of S16-08's Writer (printing, the theme topic).
      Check: `tools/siesta_test.py --filter msg` on Windows and LazyOS; the
      Writer prints to `os.lazy.print` on LazyOS, with a screenshot.
      Needs: S10-03, S10-06, S16-08.
      Status (2026-12-13): the class path and `samples/siesta/echo` are done;
      `siesta_test --filter msg` passes on Windows, and inside LazyOS
      `SiestaEcho` passes (`MsgDemo` is `not-lazyos`, as `Events` is: its
      listener crosses an app's interface). Open until S16-08's Writer
      exists: its printing, and the theme, which LazyOS announces on
      confd's `system/confd/changed/sys/ui/theme`.

Gate: `samples/siesta/healthwatch`, written in Siesta, subscribes to
`system/health/+`, shows it in a `lazy.ui` list, posts a notification on
errors and serves `app.healthwatch.status`, which a Java client queries, on
LazyOS.
Gate passed (2026-12-13) in LazyOS's `lazyvm_s10.json` desktop session:
Health watch lists the services, posts "gate is down" when a service is
reported down, and Health check (Java) queries it ("23 services, 1 not ok:
gate") and posts its own notification; screenshots read. Deviation awaiting
the owner: the service is `app.org.lazyvm.healthwatch.status`, because LazyOS
lets an app serve only names under its own id. Fixed on the way: the shell
now finds an app installed after login whose calls come from another thread,
and an idle Messenger app no longer takes a core (the reactor drains its
waker, and a park with answers waiting does not sleep).

## S12. Explore: AWT on xui

Goal: decide whether `java.awt` can be built on xui, tiny-skia and
cosmic-text, far enough to run drawing code and simple games, and to be the
base S13's Swing needs. There are no native peers: every AWT window is one xui
surface, and components are drawn by Java.

- [ ] S12-01 Feasibility note `docs/awt.md`. Map onto tiny-skia and
      cosmic-text: `Graphics2D`, `Color`, `Font`/`FontMetrics`, `BasicStroke`,
      `java.awt.geom`, `AffineTransform`, `BufferedImage` and `java.awt.image`
      (raster, color models for the common types). Map onto an xui surface:
      `Toolkit`, `EventQueue` (one dispatch thread, which is the xui UI thread
      or bridged to it), `Window`/`Frame`/`Dialog`, `Component`/`Container`,
      focus, the cursor, the five common layout managers, key, mouse and window
      events, and the clipboard through `java.awt.datatransfer`. Out:
      heavyweight peers (`Button`, `TextField` and the rest of the AWT widgets
      may be drawn simply or left out), printing, drag and drop,
      `java.awt.im`, and accessibility. The note lists classes, their estimated
      size, and what S13 needs from AWT.
      Check: the note ends with a go/no-go recommendation and an estimate; the owner decides.
- [ ] S12-02 (if go) Drawing spike: `Graphics2D` shapes, strokes, transforms,
      text and images in a `Frame` + `Canvas`, with key and mouse listeners, on
      both platforms.
      Check: `tests/awt/Shapes` headless pixel goldens compared against the oracle JVM's rendering within a tolerance; `samples/awt-paint` screenshots on both platforms.
- [ ] S12-03 (if go) Containers and events: `EventQueue`, `invokeLater`,
      focus, the layout managers, `Window` events and `Dialog` modality.
      Check: `tests/awt/Layouts` (prints component bounds for fixed preferred sizes, diffed with the oracle), `EventOrder`.

## S13. Explore: Swing and media

Goal: decide whether a clean-room Swing subset, plus image I/O and sampled
sound, is worth building on S12. Swing is large: the Javadoc is the only
source (shared rule 1), so this stage starts with a measured scope, not code.
Needs: S12 go.

- [ ] S13-01 Feasibility note `docs/swing.md`: the Swing core (`JComponent`
      painting and double buffering, `RepaintManager`, `SwingUtilities`,
      `Timer`, actions, key bindings, borders), the widgets (`JFrame`,
      `JDialog`, `JPanel`, `JLabel`, `JButton` and toggles, `JTextField`,
      `JTextArea`, `JList`, `JComboBox`, `JScrollPane`, `JTabbedPane`,
      `JSplitPane`, menus, `JOptionPane`, `JFileChooser` over the platform),
      their models (`ListModel`, `ButtonModel`, `Document`), `BoxLayout`, and
      **one** look and feel (`LazyLookAndFeel`, drawn from LazyOS's `uitheme`
      palette) instead of Metal or Nimbus. Out: `JTable` and `JTree` (later
      candidates), `javax.swing.text.html`, rich text kits, pluggable look and
      feels beyond ours, and accessibility. The note estimates each part and
      lists real apps it would or would not run.
      Check: the note ends with a go/no-go recommendation; the owner decides.
- [ ] S13-02 (if go) Swing spike: `JFrame` with labels, buttons, text fields,
      a list and a menu bar, on both platforms.
      Check: model and event tests diffed with the oracle (`tests/swing/Models`, `ActionEvents`); look-and-feel pixels judged by our own goldens and screenshots, since our look differs from Metal by design.
- [ ] S13-03 (if go) `javax.imageio`: `ImageIO.read`/`write` for PNG, JPEG
      (read) and BMP via permissive Rust decoders, into `BufferedImage`.
      Check: `tests/imageio/RoundTrip` (pixel checksums diffed with the oracle for PNG and BMP).
- [ ] S13-04 (if go) `javax.sound.sampled`: `AudioSystem`, `Clip`,
      `SourceDataLine` and WAV files. On LazyOS it goes through
      `os.lazy.audio.v1` (read LazyOS `docs/agents/hardware.md`, sound); on
      Windows through WASAPI. `javax.sound.midi` stays out.
      Check: `tests/sound/WavInfo` (format parsing, diffed with the oracle); on LazyOS, LazyOS's `tools/sound/run.py`-style recording check of a played tone.

## S14. Proposed: javac 8 on LazyVM

Goal: a LazyOS machine compiles Java sources with javac 8 running on LazyVM.
Proposed in [`compiler.md`](compiler.md); the owner has not confirmed it. It
needs the D6 "Compiler support" row confirmed.

- [ ] S14-01 Run javac 8 on LazyVM and fill what it is missing in `lazyrt`,
      from the Javadoc. `tools.jar` is the oracle's: the top-level
      `lib/tools.jar` of the JDK 8 the oracle resolves to
      (`LAZYVM_ORACLE_JAVA`, else `java` on `PATH`). This repo does not
      carry it, and `tools/lazyos_test.py` stages it into the test image only.
      Every run compiles the sources under `tests/java` with
      `-bootclasspath dist/lazyrt.jar` (a jar, so javac's own jar reading is
      exercised) and `-extdirs ""` (so both VMs search the same paths), the `-sourcepath` of `tools/testlib.py` and the flags of
      `tools/javac.py`, and copies the tests' resources next to the classes
      as `testlib.copy_resources` does. Debug from what javac prints, its exit
      status, and exception messages and stack traces only: no `-Xtrace:interp`, `javap`,
      or bytecode or verifier dumps of `tools.jar` classes (shared rule 1);
      a `VerifyError` or `ClassFormatError` on one is reproduced with a class
      we compiled, without reading its bytecode details. If
      javac on LazyVM fails with `NoClassDefFoundError` for a `sun.*` or
      `com.sun.*` class outside `tools.jar`, stop and report.
      Files: `java/lazyrt/src/javax/{lang/model,tools,annotation/processing}`,
      `java/lazyrt/src/java/{lang,util,util/zip,util/jar,text,net}` as far as
      javac needs them, `tools/javac_on_lazyvm.py`, `tools/lazyos_test.py`.
      Check: on Windows, `tools/javac_on_lazyvm.py` compiles the sources with javac 8 on the oracle JVM and with javac 8 on LazyVM, and every class file is byte-identical. On LazyOS, `tools/lazyos_test.py --javac` compiles each test with javac 8 on LazyVM into a writable guest directory (`/tmp`) with its resources beside it, runs it there, and its transcript matches the test's `.out`. Local only: both need the oracle's `tools.jar`, so CI skips them.
      Needs: the owner's confirmation of S14 and the D6 "Compiler support" row; S4, S5 (S5-12 gives `URLClassLoader` its `file:` and `jar:` URLs), S8, S11 (the S11-05 performance pass comes first: an interpreted javac's speed is the main risk to the stage).

Gate: `tests/java/s4/Showcase` compiled by javac 8 on LazyVM matches its
`.out`, on Windows (`tools/javac_on_lazyvm.py --filter s4.Showcase --run`)
and on LazyOS (`tools/lazyos_test.py --javac --filter s4.Showcase`).

## S15. Full network stack

Goal: blocking `java.net`, non-blocking `java.nio.channels`, and TLS and HTTP
for both `java.net` and `lazy.net`, on the S7-01 socket layer. Deferred from
S7, which ships only the `lazy.net` async TCP API.

TLS and `lazy.net.Http` (S15-04, S15-05) sit on `lazy.net.Connection` alone
and need none of S15-01 to S15-03: rustls only transforms bytes, so it runs
inside the platform `Conn` on the reactor. They can be done first, which is
what `siestac`'s repositories (S17-05) wait for, so S15-04 and S15-05 may
be done before S15-01 to S15-03. Only `HttpURLConnection` (S15-06) needs
`java.net`.

- [ ] S15-01 The rest of the platform sockets: UDP, blocking calls on the
      S7-01 layer, socket options and timeouts.
      Check: `cargo test -p platform net::udp` and `net::blocking`; LazyOS `tools/lazyos_test.py --net` (from S7-01).
      Needs: S7-01.
- [ ] S15-02 `java.net`: `InetAddress`, `Socket`, `ServerSocket`,
      `DatagramSocket`, the rest of `URI` (RFC 2396 as the Javadoc says),
      `URL` (`http`; `file:` and `jar:` come with S5-12),
      `URLEncoder`/`URLDecoder`, and the exceptions (`ConnectException`,
      `SocketTimeoutException`, `UnknownHostException`).
      Check: `tests/java/net/EchoServer` (a server and client in one test on localhost), `UriParse`, `UrlParts` (both).
- [ ] S15-03 `java.nio.channels`: `SocketChannel`, `ServerSocketChannel`,
      `DatagramChannel` and `Selector` over the reactor;
      `AsynchronousSocketChannel` with `Future` and `CompletionHandler`.
      Check: `tests/java/net/SelectorEcho`, `AsyncChannelEcho`.
- [ ] S15-04 TLS through rustls and LazyOS's MIT `nettls-crypto` provider
      (pinned from LazyOS or copied, D16; no `ring`/`aws-lc`), inside the
      platform `Conn`, with the rustls glue written fresh (LazyOS's
      `nettls/src` and `lazyhttps` are GPL). Certificates are checked as
      decisions.md D16 says: by Windows through `rustls-platform-verifier`,
      and on LazyOS against its bundle at the Linux-convention path. There is no
      "trust all" switch. Exposed as `lazy.net.Tls.wrap(connection, host)` →
      `CompletionStage<Connection>`. The PR states the size it adds on both
      platforms (a probe measured about 375 KB gzipped on Windows, D16).
      Check: `tests/java/lazy/net/TlsLocal` against a local test server with a test CA added as an extra root (D16): a handshake, a wrong host and an expired certificate refused (both); `python tools/licenses.py`; `python tools/size.py` (both).
      Needs: S7-01.
- [ ] S15-05 `lazy.net.Http.get/post` → `CompletionStage<Response>` over
      `Tcp` and `Tls.wrap`: HTTP/1.1, `Content-Length` and chunked bodies,
      redirects (never from `https` to `http`), a body size cap, streaming
      bodies.
      Check: `tests/java/lazy/net/HttpLocal` against `tools/test_http_server.py` (both).
- [ ] S15-06 `HttpURLConnection` (HTTP/1.1, chunked, redirects, keep-alive)
      for `http` and `https`, sharing S15-05's protocol code.
      Check: `tests/java/net/HttpUrlConn`.
      Needs: S15-02, S15-04, S15-05.

Gate: `samples/fetch` downloads a page over HTTPS with `lazy.net.Http` and
prints its status and size on both platforms (manual live run, recorded in the PR).

## S16. Proposed: the Siesta language

Goal: a LazyOS machine compiles programs for LazyVM with `siestac`, a native
compiler for Siesta, a small language with Java's syntax and a reduced
rule set, LazyRAD builds its forms in it, `async`/`await` make
LazyOS's asynchronous APIs read like blocking code, and `lazy.ui` and
Messenger apps need little plumbing. Proposed in [`siesta.md`](siesta.md),
[`siesta-async.md`](siesta-async.md) and [`siesta-apps.md`](siesta-apps.md);
the owner has not confirmed it. Every item's tests run
through `tools/siesta_test.py` (siesta.md section 9): the classes run on the
oracle with `-Xverify:all` and on LazyVM, both matching the `.out`, and
mirrored `.java` tests are blessed on the oracle.

Status (2026-11-13): S16-01 to 07 done. S16-04's enum mirror is
`tests/siesta/classes/Enums` (`tests/java/s4/Showcase` does not exist yet), and
S16-06's `finally` matrix is `tests/siesta/flow/Finally`, both with Java
mirrors. S16-07's UI case is `tests/siesta/async/UiResume`, run headless on
`lazyvm-ui` now that `Ui.run` registers `Ui.executor()` as the UI thread's
`Loop.home()` (`tests/java/lazy/ui/Home`). The suite has 47 tests, run on
LazyVM and, except the `NEEDS:` ones, on the Java 8 oracle with
`-Xverify:all`; `bench/siesta` measures Siesta's code
against javac's (siesta.md section 10).
S16-08 started (2026-11-12): `samples/siesta/writer` builds with
`siestac -o writer.jar` against S9's branch; its first frame is
byte-identical to the Java port's on Windows and `samples/siesta/writer_flow.sie`
drives its dialogs headless. Not yet checked: LazyOS, and the suite run,
now possible with S9 on main (siesta-apps.md section 5).

- [x] S16-01 Lexer, parser, AST and diagnostics (siesta.md sections 4 and 8),
      in `crates/siesta`, which depends only on `crates/classfile`.
      Files: `crates/siesta/src/{lex,parse,ast,diag}*`,
      `fuzz/fuzz_targets/siesta.rs`, `tests/siesta/bad/`.
      Check: `cargo test -p siesta` parses every `tests/siesta/**/*.sie`; each
      `tests/siesta/bad` file gives its `.err` diagnostic; the fuzz target runs
      10 minutes without a panic.
      Needs: the owner's confirmation of S16.
- [x] S16-02 Types, the class path and `Signature` parsing.
      Files: `crates/siesta/src/{types,classpath,sig}.rs`.
      Check: a unit test loads every class of `dist/lazyrt.jar`, parses every
      `Signature` attribute and finds the functional interfaces of
      `java.util.function` and `lazy.async` with their single methods.
      Needs: S16-01.
- [x] S16-03 Scripts and expressions: top-level statements, locals,
      primitives, strings and interpolation, `if`, `while`, `do`, both
      `for`s, `break`, `continue`, calls, fields and constructors of the
      Java API with overloads, boxing and varargs, the missing-`return`
      check, stack maps, `classfile::writer`
      extensions, `siestac`, `siestac run`, and the size gate.
      Files: `crates/siesta/src/{infer,overload,check,gen,emit,main}*`,
      `crates/classfile/src/writer.rs`, `tools/siesta_test.py`,
      `tools/size.py`, `tests/siesta/core/`.
      Check: `tools/siesta_test.py --filter core` passes on Windows;
      `python tools/size.py --siestac` passes for the stripped musl build
      (under 2,000,000 bytes, uncompressed).
      Needs: S16-02.
- [x] S16-04 Classes and interfaces: fields, constructors, default and
      static interface methods, static nested classes, generic classes and
      methods, extending Java classes, bridge methods, `enum`, annotations.
      Files: `crates/siesta/src/{check,gen}/`,
      `tests/siesta/classes/`.
      Check: `tools/siesta_test.py --filter classes` passes on Windows,
      including a `Comparable<Point>` sorted by `Collections.sort` and a
      mirror of `tests/java/s4/Showcase`'s enums.
      Needs: S16-03.
- [x] S16-05 Lambdas and method references through `LambdaMetafactory`,
      captures (changed ones in a shared array), trailing lambdas, method
      type inference.
      Files: `crates/siesta/src/{infer,check,gen}*`,
      `tests/siesta/blocks/`.
      Check: `tools/siesta_test.py --filter blocks` passes on Windows, with a
      stream pipeline ending in `collect(Collectors.toList())` that needs no cast,
      and a `lazy.async` program.
      Needs: S16-04.
- [x] S16-06 Casts, `instanceof` with a binding, arrow `switch`, cascades,
      collection literals, `try`/`catch`/`finally` and `throw`.
      Files: `crates/siesta/src/{check,gen}/`,
      `tests/siesta/flow/`.
      Check: `tools/siesta_test.py --filter flow` passes on Windows; a
      `finally` test covers `return`, `break`, `continue` and a throw out of
      each branch; each cut feature of siesta.md section 3 is refused with
      its message.
      Needs: S16-05.
- [x] S16-07 `async` and `await` (siesta-async.md): linearisation in
      the checker, frame classes and resumption in the generator, and
      `lazy.async.Loop.home()` with `lazy.ui`'s registration.
      Files: `crates/siesta/src/{anf.rs,gen/}`,
      `java/lazyrt/src/lazy/async/Loop.java`, `java/lazyrt/src/lazy/internal/`,
      `tests/siesta/async/`, `tests/lazy/async/`.
      Check: `tools/siesta_test.py --filter async` passes on Windows with the
      cases of siesta-async.md section 5 (a million completed awaits without
      `StackOverflowError`, await in `try` in a loop, cancellation removing
      the timer, a UI handler resuming on the UI thread, fire-and-forget
      failures, top-level `await`); `Loop.home()` has its own `lazy.*` test.
      Needs: S16-06; S9's `Ui.executor()` for the UI case.
- [ ] S16-08 A LazyOS app in Siesta (siesta-apps.md section 5): the Writer
      port S9 makes in Java, written again in Siesta on the same `lazy.ui`
      and `lazy.msg`.
      Files: `samples/siesta/writer/`.
      Check: headless, both ports give the same screenshots for the same
      scripted session on Windows and LazyOS; the PR records both line
      counts (without tests) and both jars' sizes.
      Needs: S16-07; the S9 Writer port; S10-02 for its Messenger calls.
- [ ] S16-09 LazyRAD forms (siesta.md section 11): the view-file shape, a
      `siesta` library API that reads and rewrites a view file for the
      designer, and form tests on `lazy.ui`.
      Files: `crates/siesta/src/view.rs`, `tests/siesta/forms/`.
      Check: `cargo test -p siesta` round-trips every `tests/siesta/forms`
      view file byte for byte and refuses the hand-edited ones in
      `tests/siesta/forms/bad`; `tools/siesta_test.py --filter forms` runs each
      form headless with a click script and matches its screenshots and
      `.out`.
      Needs: S16-06; `Ui.fixed()` and the LazyRAD widgets in `lazy.ui`
      (S9 items the owner has to accept first). The LazyRAD IDE side is a
      LazyRAD and LazyOS plan item.
- [ ] S16-10 `siestac` on LazyOS: the static musl build, staged into the image
      by the LazyOS repo (a `LOS-` item), and measured.
      Files: `tools/lazyos_test.py`, `tools/siesta_test.py`.
      Check: `tools/lazyos_test.py --siesta` compiles every `tests/siesta` test
      with `siestac` inside LazyOS and runs it there against its `.out`; a
      1,000-line test program compiles in under 200 ms there.
      Needs: S16-07 (S16-09 for the form tests).

- [ ] S16-11 Proposed: keyword methods ([`siesta-dsl.md`](siesta-dsl.md)):
      no `;` after a statement that ends with a trailing block, and receiver
      blocks (`it`, methods only, a clash is an error).
      Files: `crates/siesta/src/parse/{stmt,primary}.rs`,
      `crates/siesta/src/codegen/{call,infer,lambda}.rs`, `tests/siesta/words/`.
      Check: `tools/siesta_test.py --filter words` passes on Windows with Java
      mirrors blessed on the oracle; each `tests/siesta/words/bad` file gives
      its `.err`; every other `tests/siesta` test and `samples/siesta` program
      compiles unchanged; `python tools/size.py --siestac` passes.
      Needs: S16-07; the owner's answers to siesta-dsl.md section 9.

Gate: `samples/siesta/hello_form`, the LazyRAD hello form of siesta.md section
11, is compiled by `siestac` and run by `lazyvm` inside LazyOS with no other
toolchain, and matches its screenshot on Windows and LazyOS.

## S17. Proposed: Siesta projects and dependencies

Goal: a Siesta app with dependencies is built, run, tested and bundled by
`siestac` from a `siesta.toml`, with every jar pinned by its SHA-256 and no
build-time code. Proposed in [`siesta-build.md`](siesta-build.md); not
started, and nothing is decided until the owner answers its section 9.

- [ ] S17-01 `siesta.toml` and `siesta.lock`: the TOML subset, the lock
      lines, SHA-256, and the digest check, as a library in `crates/siesta`.
      Files: `crates/siesta/src/project/`, `fuzz/fuzz_targets/siesta.rs`.
      Check: `cargo test -p siesta project` (accepted and refused files, each
      refusal naming its line; the FIPS 180-4 test vectors; a jar whose bytes
      changed is refused); the fuzz
      target runs over both readers without a panic.
- [ ] S17-02 `siestac new`, `build`, `run` and `test` on a project, with
      dependencies that are directories or jar files.
      Files: `crates/siesta/src/{main.rs,project/}`, `tools/siesta_test.py`,
      `tests/siesta/projects/`.
      Check: `tools/siesta_test.py --filter projects` on Windows and LazyOS:
      a project with a directory dependency and a jar builds to the same
      bytes twice, runs on LazyVM and on the oracle, and its `test/` passes;
      `samples/siesta/writer` builds from a `siesta.toml` to a jar that
      renders the frame S16-08 checks.
      Needs: S17-01, S16-10 for LazyOS.
- [ ] S17-03 `siestac bundle`: bundle.md's writer in Rust, called by
      `tools/bundle.py`.
      Files: `crates/classfile/src/bundle.rs`, `crates/launcher/src/bundle.rs`,
      `crates/siesta/src/main.rs`, `tools/{bundle,pe}.py`.
      Check: `python tools/bundle_test.py` passes unchanged through the new
      writer; `python tools/size.py` and `python tools/size.py --siestac`
      pass, and the PR reports both sizes before and after.
      Needs: S17-02.
- [ ] S17-04 The missing-class report of `add` and `deps`.
      Files: `crates/siesta/src/project/missing.rs`.
      Check: `cargo test -p siesta missing` on a jar built for the test that
      refers to one class `lazyrt` has and one it lacks.
      Needs: S17-02.
- [ ] S17-05 Repositories: `siestac add group:name:version` and `fetch`
      through a Siesta program on `lazyvm`.
      Files: `crates/siesta/src/project/fetch.rs`.
      Check: `tools/siesta_test.py --filter fetch` against
      `tools/test_http_server.py` with a test CA: a jar is fetched, stored and
      locked; a wrong digest, a cut-off body and an `http` URL are refused
      (both).
      Needs: S15-04, S15-05 (not the rest of S15), S17-02; LOS-05 for LazyOS.

Gate: `samples/siesta/writer` is built and bundled into one executable by
`siestac bundle` alone, on Windows, and built by `siestac build` inside LazyOS.

## S18. Proposed: a first group of LazyOS apps in Siesta

Goal: five small LazyOS desktop apps, today Rust on xui, rewritten in Siesta
on `lazy.ui` and `lazy.msg`, packaged by LazyOS's `tools/lazyvm/package.py`,
and shipped in place of the Rust app in an image built with a switch, so the
same session script drives either. The group was picked from a survey of
LazyOS's `xui-app/src/bin` (2026-12-13) for small size, few Messenger
interfaces and no shared memory; each port adds the `lazy.ui` or `lazy.os`
piece it needs, proposed in [`siesta-apps.md`](siesta-apps.md) section 3.
Proposed; the owner has not confirmed it.

Rules for every port:
- The Siesta app keeps the Rust app's window title, menu name, category and
  behaviour; its evidence lines use `lazy.os.Trace` (`APP:STEP:PASS[:detail]`),
  and the Rust app's session script is updated to the new lines in the same
  LazyOS change, with the Rust app's own lines kept until it is retired.
- It is packaged with `package.py --system-name os.lazy.<id>`; its grants are
  derived, then compared with the Rust package's manifest. A grant the Rust
  app has and the port does not need is dropped; one the port needs and the
  Rust app lacks is a finding to explain.
- The LazyOS side is a build switch, `LAZYOS_SIESTA_APPS=<id,...>`, with a
  `run_demo.py` flag and a GUI control, that ships the Siesta package under the
  core package's id instead of the Rust one (LazyOS's AGENTS.md, "Every
  application must be launchable from both front ends").
- "Both" means: on Windows, the app's model and window run headless under
  `tools/siesta_test.py` (`NEEDS: ui`), against the loopback broker for its
  Messenger calls; on LazyOS, its session script passes with the switch on,
  with screenshots read and no `LABEL:DENY` for the app.
- Size and speed are measured against the Rust app: the `.lzp` size, the time
  from the launch click to the app's `UP` line, and idle CPU (LazyOS's
  `PERF:CPU` lines; an idle app must not show up there).

- [ ] S18-01 Counter (`xui-app/src/bin/counter.rs`, 115 lines): a label and a
      button, no Messenger. The smoke test for the switch and the packaging.
      Check: LazyOS `examples/xui_counter.json` with
      `LAZYOS_SIESTA_APPS=counter`, its screenshot against the Rust app's.
- [ ] S18-02 Calculator (`xui-app/crates/calc`, about 950 lines; the engine,
      about 490, is pure logic and ports first, with its tests). Needs a grid
      layout and keys beyond letters and digits.
      Check: the engine's Rust tests ported to a Siesta test with the same
      cases, both; `examples/xui_calc.json` (re-measured from `UI:WIDGET`
      names, not pixels) on LazyOS.
      Needs: `Ui.grid` and `Window.onKey` (siesta-apps.md section 3).
- [ ] S18-03 Network status (`xui-app/src/bin/netstatus.rs` and
      `src/net/wifimodel.rs`, about 760 lines plus `libs/trayclient`): a
      windowless tray item over the `system/net/...` topics. The first resident
      app and the first tray item on LazyVM.
      Check: `examples/tray_applets.json` on LazyOS (`NETSTATUS:UP`, the
      tooltip after a link change); the tray model headless on Windows against
      topics published on the loopback broker.
      Needs: `lazy.os.Tray` and the resident lifecycle (`os.lazy.init.app.v1`
      watch, reopen, quit), both new in `lazy.os`; and in LazyOS, the tray
      service matching a sender by its label as `notify` does, since a LazyVM
      app calls from its reactor thread, not its main task.
- [ ] S18-04 Volume (`xui-app/src/bin/volume.rs` and `volume/`, about 480
      lines): a tray menu with radio items, mute and the wheel, over
      `os.lazy.audio.mixer.v1` and `os.lazy.confd.v1`.
      Check: `examples/volume_outputs.json` on LazyOS.
      Needs: S18-03; tray menus with radio items and scroll events.
- [ ] S18-05 Fabric monitor, names and topics (`xui-app/src/bin/fabricmon.rs`
      and `fabricmon/`): tabs, sortable lists, a status bar and a one-second
      refresh over `os.lazy.messenger.registry.v1` and `topics.v1`. The
      fabric counters tab reads a syscall with no IDL and stays in Rust until
      LazyOS publishes those counters through an interface.
      Check: `examples/xui_fabricmon.json` (its names and topics steps) on
      LazyOS; a list refresh keeps the selected row.
      Needs: `ListView` sorting and a refresh that keeps the selection.

Gate: an image with `LAZYOS_SIESTA_APPS=counter,calc,netstatus,volume,fabricmon`
boots to a desktop where the five run from the start menu and the tray, each
session script passes, no app shows in `PERF:CPU` while idle, and the report
lists each app's size and start time against the Rust one. The system
monitor (sysmon, over `sysmond`'s topics, with a drawn graph) is the next
candidate.

## LazyOS-side work items

These land in the LazyOS repo. Read its `AGENTS.md` and
`docs/agents/lazyvm.md` first.

- [ ] LOS-01 Test hook: a `LAZYOS_LAZYVM` build switch that embeds a staged
      directory (the musl `lazyvm`, `lazyrt.jar`, the tests) and a `run_demo.py
      --lazyvm-test` mode that runs the suite and prints `LAZYVM:TEST:<name>:PASS|FAIL`.
- [x] LOS-02 The musl `lazyvm-ui` binary staged beside `lazyvm`, a display
      grant and launcher entry for `lazyvm-ui` apps (like any xui app), plus
      a `--lazyvm-ui` demo.
- [ ] LOS-03 `midlc --java` and `lazy-api.jar` (S10-01).
- [x] LOS-04 The core package, MIME type and app packaging (S10-05); the
      runtime is staged rather than packaged, see S10-05.
- [ ] LOS-05 Proposed (S17-05): a `libs/fhs` path for `siestac`'s jar store,
      and `siestac` as a developer tool whose package may use the network.
