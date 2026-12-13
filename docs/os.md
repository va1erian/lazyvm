# `lazy.os`: the operating system, for LazyVM programs

`lazy.os` gives a program the parts of LazyOS an app uses besides its
windows (`lazy.ui`) and its own services (`lazy.msg`): its folders, evidence
lines, the clipboard, opening a file with its app, and notifications
(plan-2 S10-04). It is written for Siesta first and reads the same from Java.

It is built on the classes `midlc --java` generates from LazyOS's IDL, so it
ships in `lazy-api.jar` with them, not in `lazyrt.jar`
([`msg.md`](msg.md) section 8). Where `lazy-api.jar` is installed beside
`lazyrt.jar` (LazyOS's `/system/lazyvm/lib`), `lazyvm` and `siestac` put it
last on every program's class path (`classfile::jar::with_installed_api`), so
a program compiles and runs against it without naming it, and a class the
program brings itself wins. Its source is `java/lazyapi/src/lazy/os/`.
Nothing in it shows a Messenger type: no client, codec, channel or generated
struct appears in a signature, and `tools/check_rules.py` fails the build if
one does. A failure is a `lazy.msg.MessengerException` with its errno, as
everywhere in `lazy.msg`.

```siesta
import lazy.os.*;

Trace.pass("NOTES:UP");                                   // NOTES:UP:PASS
var file = Dirs.appData("app.notes") + "/notes.txt";
await Clipboard.setText("copied from Notes");
var opened = await Open.file(file);                       // os.lazy.editor (text/plain, launched)
var toast = await Notification.error("Save failed").body(reason).action("Retry").post();
toast.onAction { label -> save(); };
```

## Dirs

`home()`, `desktop()`, `temp()` and `appData(app)` are paths as strings.
Nothing is created.

- On LazyOS the home is `HOME`, which LazyOS sets for every app it starts in
  a session. A program with no home (LazyVM's test boot is no login session)
  gets an `IllegalStateException` from `home()`, `desktop()` and `appData()`,
  never a made-up path. The desktop and each app's data folder are under it, named by
  LazyOS's layout (`fhs`: `Desktop`, `.apps/<app id>`), and temp is `/tmp`.
  `lazyvm-ui` installs that layout (`platform::os`, from LazyOS's `fhs`
  crate), so no LazyOS path is written in LazyVM.
- Elsewhere the home is `user.home`, the same names hang under it, and temp
  is `java.io.tmpdir`.
- `appData` takes one name of ASCII letters, digits, `.`, `-` and `_` (a
  package id), and refuses anything that could leave the folder.

## Trace

`Trace.pass("WRITER:SAVE")` writes `WRITER:SAVE:PASS`; `pass(stage, detail)`
and `fail(stage, detail)` add the detail after a colon, with control
characters made spaces. A stage is upper-case words joined by `:`.

On LazyOS (`lazyvm-ui`) a line goes to the console in one write, as LazyOS's
own trace API writes it, so session scripts and `dbgd` read it off the serial
port and no other program's output can tear it. An app LazyOS confines (its
manifest names files) may not open the console, and its lines go to standard
output, as an xui app's do. Elsewhere, and from the plain `lazyvm`, lines go
to standard output.

## Clipboard

`setText(text)` and `text()`, through `os.lazy.clipboard.v1`. Text travels
inside the message, at most `Clipboard.MAX_BYTES` (8 KiB) of UTF-8, the
service's inline cap. Larger text fails with `EMSGSIZE` both ways, never cut
and never read as empty: LazyOS moves more through shared memory, which
`lazy.msg` does not expose. `text()` is `""` when the clipboard holds no
text. The service keeps one clipboard per login session.

## Open

`Open.file(path)` asks `os.lazy.mimed` to open the file with the app its type
is associated with, and completes with an `Opened` (`app()`, `type()`,
`launched()`). `Open.typeOf(path)` is the MIME type LazyOS gives it. Without
`init` (LazyVM's test boot) nothing can be launched: `launched()` is false,
and the request is still announced on `system/events/open/<app>`.

## Notifications

`Notification.info|success|warn|error(title)`, then `body`, `action(label)`,
`timeout(millis)`, `progress(percent)`, and `post()`, which completes with a
`Toast` once LazyOS's shell shows it. A `Toast` has `id()`, `close()`,
`onClick(handler)`, `onAction(handler)` (given the button's label) and
`whenClosed()` (completed with why: `user`, `timeout`, `replaced`, `sender`,
`restart` or `muted`).

The first post listens to the shell's events for the whole program, and the
handlers run on the home of the thread that made it. The shell decides who
may post: an app LazyOS started in the user's session whose package lists
`os.lazy.notify.v1` (S10-05 writes that grant from the jar); anything else is
refused with `EACCES`.

## Packaging and serving other apps

LazyOS's `tools/lazyvm/package.py --jar app.jar --system-name <id> --out
app.lzp` writes the package's grants from the jar's calls into generated
classes, directly or through `lazy.os` (LazyOS `docs/agents/lazyvm.md`).
`tools/msg_app.py` builds a Java or Siesta app with interfaces of its own (a
`.midl` beside its sources), whose generated classes go into its jar.

An installed app may serve only interfaces of its own domain,
`<system_name>.<name>.vN`, under `app.<system_name>.<name>`; `package.py`
refuses anything else, and another app that lists the interface may resolve
that name (LazyOS's `pkgstore`). `samples/siesta/healthwatch` serves
`org.lazyvm.healthwatch.status.v1` that way, and `samples/healthcheck` calls
it. User packages may not use `os.lazy.*` ids, which belong to the image.

## Checks

- `tests/java/lazy/os/Local`: the folders and trace lines with no service,
  on Windows and in LazyOS.
- `tests/java/lazy/os/Services` (`NEEDS: lazyos-msg`): the folders of
  LazyOS's layout, the clipboard through `clipboardd` and a file's type and
  app through `mimed`, inside LazyOS, where LazyOS's `lazyvm` fixture starts
  both services beside `messengerd`.
- Notifications and the console trace line need a desktop session, LazyShell
  and an installed app, so they are checked by LazyOS's session script for
  the packaged sample (S10-05).
