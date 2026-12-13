//! The `lazyvm` command line: `lazyvm [options] <main class> [args...]`.
//!
//! It accepts the options IntelliJ and the `java` launcher pass
//! (docs/decisions.md D3) and ignores the IDE-only ones. Two binaries share
//! it: `lazyvm` (`src/main.rs`) and `lazyvm-ui` (`crates/launcher-ui`), which
//! adds the `lazy.ui` natives and so links xui (docs/ui.md, "Size").

mod bundle;
mod extract;
mod jarfile;
mod options;
mod silent;

use std::process::ExitCode;

use bundle::Bundle;
use options::{Command, Launch};
use vm::verify::VerifyMode;
use vm::{ClassPath, Value, Vm, VmError};

/// The exit status for an internal VM failure, as in `sysexits.h`.
const EXIT_INTERNAL: u8 = 70;
/// Reserved, not committed, by the OS until used (`build.rs` on Windows).
#[cfg_attr(windows, allow(dead_code))]
const VM_STACK_BYTES: usize = 256 << 20;

/// Observed on Java 8: a smaller `-Xmx` is refused. The VM's own needs are less,
/// but must not be near it (docs/design/threads.md, "Out of memory").
const MIN_HEAP_BYTES: usize = 1 << 20;

/// Natives registered after `natives::register_all`, by the binary.
pub type Extra = &'static [fn(&mut Vm)];

/// `eprintln!` through `platform::err_line`, so that a windowed bundle keeps
/// the line for its error box (`silent.rs`).
macro_rules! err_line {
    ($($t:tt)*) => {
        platform::err_line(&format!($($t)*))
    };
}

/// The whole command line: parse, run the VM, flush, exit.
pub fn main(extra: Extra) -> ExitCode {
    // Arguments are kept as UTF-16 units: a Windows command line may hold unpaired
    // surrogates, which `std::env::args` would panic on and which Java must see intact.
    let args: Vec<options::Arg> = std::env::args_os()
        .skip(1)
        .map(|a| platform::wtf::to_units(&a))
        .collect();
    let exe = options::binary_path();
    // A self-contained executable runs its own application (docs/bundle.md).
    // Started windowed, without a console, its errors go in a box.
    let silent = silent::no_stderr();
    let code = match bundle::load(exe.clone()) {
        Ok(b) => {
            if silent && b.is_some() {
                silent::arm(exe.as_deref());
            }
            launch(args, b, extra)
        }
        Err(msg) => {
            if silent {
                silent::arm(exe.as_deref());
            }
            err_line!("lazyvm: {msg}");
            ExitCode::from(1)
        }
    };
    if code != ExitCode::SUCCESS {
        silent::report();
    }
    code
}

/// Parses `args` (a bundle's own first), then runs the VM.
fn launch(args: Vec<options::Arg>, bundle: Option<Bundle>, extra: Extra) -> ExitCode {
    let args = match &bundle {
        Some(b) => b.command_line(args),
        None => args,
    };
    let launch = match options::parse(&args) {
        Ok(Command::Run(launch)) => *launch,
        Ok(Command::Version) => {
            print_version();
            return ExitCode::SUCCESS;
        }
        Ok(Command::Help) => {
            println!("{}", options::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(msg) => {
            err_line!("lazyvm: {msg}\n{}", options::USAGE);
            return ExitCode::from(2);
        }
    };
    if launch.options.heap_limit < MIN_HEAP_BYTES {
        // On stdout, as on Java 8.
        println!("Error occurred during initialization of VM");
        println!("Too small initial heap");
        return ExitCode::from(1);
    }
    let code = match run_vm(launch, bundle, extra) {
        Ok(code) => code,
        Err(msg) => internal(&msg),
    };
    let _ = platform::flush(platform::Stream::Out);
    let _ = platform::flush(platform::Stream::Err);
    code
}

/// Loading, initialization and calls from natives recurse on the Rust stack
/// (bounded by `Options::max_nesting`); give the VM room for that. On
/// Windows the VM keeps the main thread, which windows need (`build.rs`
/// sizes its stack); elsewhere it gets a thread of its own.
#[cfg(windows)]
fn run_vm(launch: Launch, bundle: Option<Bundle>, extra: Extra) -> Result<ExitCode, String> {
    let run = std::panic::AssertUnwindSafe(move || run(launch, bundle, extra));
    std::panic::catch_unwind(run).map_err(|_| "the VM thread panicked".to_string())
}

#[cfg(not(windows))]
fn run_vm(launch: Launch, bundle: Option<Bundle>, extra: Extra) -> Result<ExitCode, String> {
    let vm_thread = std::thread::Builder::new()
        .name("main".into())
        .stack_size(VM_STACK_BYTES)
        .spawn(move || run(launch, bundle, extra));
    match vm_thread.map(|t| t.join()) {
        Ok(Ok(code)) => Ok(code),
        Ok(Err(_)) => Err("the VM thread panicked".into()),
        Err(e) => Err(format!("cannot start the VM thread: {e}")),
    }
}

/// On stderr, in the `<name> version "<version>"` shape IDEs parse.
fn print_version() {
    let v = env!("CARGO_PKG_VERSION");
    err_line!("lazyvm version \"1.8.0\"");
    err_line!("LazyVM Runtime Environment (build {v})");
    err_line!("LazyVM (build {v}, interpreted mode, runs Java 8 bytecode)");
}

fn run(mut launch: Launch, bundle: Option<Bundle>, extra: Extra) -> ExitCode {
    if launch.show_version {
        print_version();
    }
    // `java.class.path` is what the user gave, empty entries included: the jar alone under
    // -jar (the jar a runner jar runs, `jarfile`).
    let mut classpath_text = launch.classpath_text.clone();
    if let Some(jar) = &launch.jar {
        match jarfile::resolve(jar, &launch.args) {
            Ok(j) => {
                launch.main_class = Some(j.main_class.encode_utf16().collect());
                classpath_text = j
                    .classpath
                    .first()
                    .map(|p| vm::wtf::to_units(p.as_os_str()))
                    .unwrap_or_default();
                launch.classpath = j.classpath;
                launch.args = j.args;
            }
            Err(msg) => {
                err_line!("{msg}");
                return ExitCode::from(1);
            }
        }
    }
    // A check of everything, whatever other `-Xverify` the command line has.
    if launch.verify_check {
        launch.options.verify = VerifyMode::All;
    }
    // The debugger reads named locals, which are otherwise dropped on load.
    classfile::keep_local_variables(launch.options.jdwp.is_some());
    let classpath = match bundle {
        Some(b) => b.classpath(),
        None => ClassPath::open(
            &launch.boot_classpath,
            &classfile::jar::with_installed_api(&launch.boot_classpath, &launch.classpath),
        ),
    };
    let mut vm = Vm::new(classpath, launch.options.clone());
    natives::register_all(&mut vm);
    for register in extra {
        register(&mut vm);
    }
    for (k, v) in platform::default_properties() {
        let name: Vec<u16> = k.encode_utf16().collect();
        vm.set_property(&name, vm::wtf::to_units(&v));
    }
    for (k, v) in &launch.properties {
        vm.set_property(k, v.clone());
    }
    // Whichever of -cp and -Djava.class.path came last decided the class path (as with the
    // oracle); the property says what was loaded from, and -jar replaces both.
    let name: Vec<u16> = "java.class.path".encode_utf16().collect();
    vm.set_property(&name, classpath_text);
    if let Err(e) = vm.boot() {
        err_line!("lazyvm: cannot start: the class library is missing or broken ({e})");
        err_line!("  boot class path: {:?}", launch.boot_classpath);
        return ExitCode::from(1);
    }
    if launch.verify_check {
        return verify_check(&mut vm);
    }
    if let Some(config) = &launch.options.jdwp
        && let Err(msg) = vm.start_debugger(config)
    {
        err_line!("ERROR: {msg}");
        return ExitCode::from(1);
    }
    let main_class = launch.main_class.clone().unwrap_or_default();
    let result = match String::from_utf16(&main_class) {
        Ok(name) => run_main(&mut vm, &name, &launch.args),
        // Class names are well-formed text, so a name with an unpaired surrogate names no
        // class; looking up its lossy spelling could find a different one.
        Err(_) => {
            let shown = String::from_utf16_lossy(&main_class);
            err_line!("Error: Could not find or load main class {shown}");
            Err(VmError::Exit(1))
        }
    };
    let code = match finish(&mut vm, result) {
        Ended::Exit(code) => code,
        Ended::Main(code) => after_main(&mut vm, code),
    };
    vm.debugger_vm_death();
    code
}

/// `-Xverify:check`: every class on the class paths, one line per failure.
fn verify_check(vm: &mut Vm) -> ExitCode {
    let names = vm.classpath.class_names();
    let mut failed = 0;
    for name in &names {
        let linked = vm.load_class(name).and_then(|c| vm.link_class(c));
        if let Err(e) = linked {
            println!("FAIL {name}: {e}");
            failed += 1;
        }
    }
    println!("verified {} classes, {failed} failed", names.len());
    ExitCode::from(u8::from(failed > 0))
}

/// How the main thread ended.
enum Ended {
    /// `main` returned (`SUCCESS`) or its uncaught exception was reported.
    Main(ExitCode),
    /// `System.exit`, `Runtime.halt` or a VM failure: nothing else runs.
    Exit(ExitCode),
}

/// After `main`, the VM lives on until the last non-daemon thread ends,
/// then runs the shutdown hooks (`Runtime.addShutdownHook`).
fn after_main(vm: &mut Vm, code: ExitCode) -> ExitCode {
    match vm.shutdown_after_main() {
        Ok(()) | Err(VmError::Throw(_)) => code,
        Err(VmError::Exit(c)) => ExitCode::from(c as u8),
        Err(e) => internal(&e.to_string()),
    }
}

/// Loads the main class and calls `public static void main(String[])`.
fn run_main(vm: &mut Vm, main_class: &str, args: &[options::Arg]) -> Result<(), VmError> {
    let internal = main_class.replace('.', "/");
    let class = match vm.load_class(&internal) {
        Ok(c) => c,
        Err(VmError::Pending {
            class: "java/lang/NoClassDefFoundError",
            ..
        }) => {
            err_line!("Error: Could not find or load main class {main_class}");
            return Err(VmError::Exit(1));
        }
        Err(e) => return Err(e),
    };
    let main = vm
        .find_in_class(class, "main", "([Ljava/lang/String;)V", false)
        .filter(|&m| vm.method(m).is_static() && vm.method(m).access & 0x0001 != 0);
    let Some(main) = main else {
        err_line!(
            "Error: Main method not found in class {main_class}, please define the main method as:"
        );
        err_line!("   public static void main(String[] args)");
        return Err(VmError::Exit(1));
    };
    vm.initialize(class)?;
    let len = i32::try_from(args.len()).map_err(|_| VmError::OutOfMemory)?;
    let array = vm.new_array_of("Ljava/lang/String;", len)?;
    for (i, a) in args.iter().enumerate() {
        let s = vm.new_string_utf16(a)?;
        vm.heap
            .array_mut(array)?
            .store(i, Value::Ref(Some(s)), false)?;
    }
    vm.invoke(main, &[Value::Ref(Some(array))])?;
    Ok(())
}

/// Turns the outcome of `main` into an exit status, printing an uncaught
/// exception the way `ThreadGroup.uncaughtException` does.
fn finish(vm: &mut Vm, result: Result<(), VmError>) -> Ended {
    vm.prof_report();
    let err = match result {
        Ok(()) => return Ended::Main(ExitCode::SUCCESS),
        Err(VmError::Exit(code)) => return Ended::Exit(ExitCode::from(code as u8)),
        Err(VmError::Internal(msg)) => return Ended::Exit(internal(&msg)),
        Err(e) => e,
    };
    let ex = match vm.materialize(err) {
        Ok(ex) => ex,
        Err(VmError::Exit(code)) => return Ended::Exit(ExitCode::from(code as u8)),
        Err(e) => return Ended::Exit(internal(&e.to_string())),
    };
    match report_uncaught(vm, ex) {
        Ok(()) => Ended::Main(ExitCode::from(1)),
        Err(VmError::Exit(code)) => Ended::Exit(ExitCode::from(code as u8)),
        // With the heap full, the error can come before the handler starts.
        Err(e) if e.is_catchable() => match vm.report_handler_failure(&e) {
            Ok(()) => Ended::Main(ExitCode::from(1)),
            Err(e) => Ended::Exit(internal(&e.to_string())),
        },
        Err(e) => Ended::Exit(internal(&e.to_string())),
    }
}

fn report_uncaught(vm: &mut Vm, ex: vm::Ref) -> Result<(), VmError> {
    let class = vm.load_class("lazy/internal/VM")?;
    vm.initialize(class)?;
    let uncaught = vm
        .find_in_class(class, "uncaught", "(Ljava/lang/Throwable;)V", false)
        .ok_or_else(|| VmError::Internal("lazy.internal.VM.uncaught is missing".into()))?;
    vm.invoke(uncaught, &[Value::Ref(Some(ex))])?;
    Ok(())
}

fn internal(msg: &str) -> ExitCode {
    err_line!("lazyvm: internal error: {msg}");
    ExitCode::from(EXIT_INTERNAL)
}
