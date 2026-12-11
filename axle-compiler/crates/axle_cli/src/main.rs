use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// The runtime is embedded so `axle test` and `axle build` work from any
/// working directory.
const AXLE_RUNTIME_C: &str = include_str!("../../../runtime/axle_runtime.c");

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    match args.as_slice() {
        [_, flag] if flag == "--version" => {
            println!("Axle compiler 0.1.0");
            ExitCode::SUCCESS
        }
        [_, flag] if flag == "--help" || flag == "-h" => {
            print_usage();
            ExitCode::SUCCESS
        }
        [_, command, path] if command == "parse" => parse_file(path),
        [_, command, path] if command == "check" => check_file(path),
        [_, command, path] if command == "ir" => ir_file(path),
        [_, command, path] if command == "cfg" => cfg_file(path),
        [_, command, path] if command == "opt" || command == "optimize" => opt_file(path),
        [_, command, path] if command == "qbe" => qbe_file(path),
        [_, command, path] if command == "build" => build_file(path, None),
        [_, command, path, flag, output] if command == "build" && flag == "-o" => {
            build_file(path, Some(output))
        }
        [_, command] if command == "test" => test_cases(None),
        [_, command, path] if command == "test" => test_cases(Some(path)),
        _ => {
            print_usage();
            ExitCode::from(2)
        }
    }
}

fn print_usage() {
    eprintln!(
        "Usage: axle <command>\n\
         \n\
         Commands:\n\
         \x20 --version                 Print the compiler version\n\
         \x20 parse <file.axl>          Parse and report the function count\n\
         \x20 check <file.axl>          Type-check a program\n\
         \x20 ir <file.axl>             Print the typed IR\n\
         \x20 cfg <file.axl>            Print the unoptimized CFG\n\
         \x20 opt <file.axl>            Print the optimized CFG\n\
         \x20 qbe <file.axl>            Emit optimized QBE IL\n\
         \x20 build <file.axl> [-o p]   Compile and link a native executable\n\
         \x20 test [dir]                Compile and run .axl test cases"
    );
}

fn parse_file(path: &str) -> ExitCode {
    match load_program(path) {
        Ok((_, program)) => {
            println!("Parsed {} function(s) from {path}", program.functions.len());
            ExitCode::SUCCESS
        }
        Err(status) => status,
    }
}

fn check_file(path: &str) -> ExitCode {
    match load_checked(path) {
        Ok(_) => {
            println!("Type check passed for {path}");
            ExitCode::SUCCESS
        }
        Err(status) => status,
    }
}

fn ir_file(path: &str) -> ExitCode {
    let (_, program, type_info) = match load_checked(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };

    match axle_ir::lower(&program, &type_info) {
        Ok(ir) => {
            println!("{ir:#?}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "axle: IR lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            ExitCode::FAILURE
        }
    }
}

fn cfg_file(path: &str) -> ExitCode {
    match load_cfg(path) {
        Ok((_, cfg)) => {
            println!("{cfg:#?}");
            ExitCode::SUCCESS
        }
        Err(status) => status,
    }
}

fn opt_file(path: &str) -> ExitCode {
    let (source, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };

    match axle_opt::optimize(&cfg, &source) {
        Ok(optimized) => {
            println!("{:#?}", optimized.program);
            eprintln!(
                "axle: folded {} constant(s), propagated {} local load(s), folded {} branch(es), removed {} block(s), {} phi(s), {} dead store(s), {} dead value(s)",
                optimized.stats.folded_constants,
                optimized.stats.propagated_locals,
                optimized.stats.folded_branches,
                optimized.stats.removed_blocks,
                optimized.stats.removed_phis,
                optimized.stats.removed_dead_stores,
                optimized.stats.removed_dead_values,
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "axle: optimization failed at byte {}: {}",
                error.span.offset, error.message
            );
            ExitCode::FAILURE
        }
    }
}

fn qbe_file(path: &str) -> ExitCode {
    let (source, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };

    let optimized = match axle_opt::optimize(&cfg, &source) {
        Ok(optimized) => optimized.program,
        Err(error) => {
            eprintln!(
                "axle: optimization failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };

    match axle_codegen::emit_qbe(&optimized, &source) {
        Ok(qbe) => {
            print!("{qbe}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "axle: QBE code generation failed at byte {}: {}",
                error.span.offset, error.message
            );
            ExitCode::FAILURE
        }
    }
}

fn build_file(path: &str, output: Option<&str>) -> ExitCode {
    let (source, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };

    let optimized = match axle_opt::optimize(&cfg, &source) {
        Ok(optimized) => optimized.program,
        Err(error) => {
            eprintln!(
                "axle: optimization failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };

    let qbe_il = match axle_codegen::emit_qbe(&optimized, &source) {
        Ok(qbe) => qbe,
        Err(error) => {
            eprintln!(
                "axle: QBE code generation failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };

    let output_path = output.map_or_else(|| default_output_path(path), PathBuf::from);
    match link_native_binary(&qbe_il, &output_path) {
        Ok(()) => {
            println!("Built {}", output_path.display());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("axle: build failed: {message}");
            ExitCode::FAILURE
        }
    }
}

fn default_output_path(source_path: &str) -> PathBuf {
    let path = Path::new(source_path);
    let directory = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .unwrap_or_else(|| std::ffi::OsStr::new("axle"));
    directory.join(stem)
}

fn link_native_binary(qbe_il: &str, output_path: &Path) -> Result<(), String> {
    let qbe = env::var("AXLE_QBE").unwrap_or_else(|_| "qbe".to_owned());
    let compiler = env::var("AXLE_CC")
        .or_else(|_| env::var("CC"))
        .unwrap_or_else(|_| "cc".to_owned());

    let directory = build_temp_directory()?;
    let il_path = directory.join("program.ssa");
    let assembly_path = directory.join("program.s");
    let runtime_path = directory.join("axle_runtime.c");

    let result = (|| {
        fs::write(&il_path, qbe_il)
            .map_err(|error| format!("could not write temporary QBE IL: {error}"))?;
        fs::write(&runtime_path, AXLE_RUNTIME_C)
            .map_err(|error| format!("could not write temporary runtime source: {error}"))?;

        run_tool(
            &qbe,
            &[
                "-t".to_owned(),
                "amd64_sysv".to_owned(),
                "-o".to_owned(),
                assembly_path.display().to_string(),
                il_path.display().to_string(),
            ],
        )
        .map_err(|error| format!("{error}\ninstall QBE or set AXLE_QBE"))?;

        run_tool(
            &compiler,
            &[
                assembly_path.display().to_string(),
                runtime_path.display().to_string(),
                "-o".to_owned(),
                output_path.display().to_string(),
            ],
        )
        .map_err(|error| format!("{error}\ninstall a C compiler or set CC"))?;

        Ok(())
    })();

    let _ = fs::remove_dir_all(&directory);
    result
}

fn build_temp_directory() -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    let directory = env::temp_dir().join(format!("axle-build-{}-{sequence}", std::process::id()));
    fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create '{}': {error}", directory.display()))?;
    Ok(directory)
}

fn load_program(path: &str) -> Result<(String, axle_parser::Program), ExitCode> {
    let source = fs::read_to_string(path).map_err(|error| {
        eprintln!("axle: could not read '{path}': {error}");
        ExitCode::FAILURE
    })?;

    match axle_parser::parse(&source) {
        Ok(program) => Ok((source, program)),
        Err(error) => {
            eprintln!("axle: {path}:{}:{}: {error}", error.line, error.column);
            Err(ExitCode::FAILURE)
        }
    }
}

fn load_checked(
    path: &str,
) -> Result<(String, axle_parser::Program, axle_types::TypeInfo), ExitCode> {
    let (source, program) = load_program(path)?;

    match axle_types::check(&program, &source) {
        Ok(type_info) => Ok((source, program, type_info)),
        Err(errors) => {
            for error in errors {
                eprintln!(
                    "axle: {path}:{}:{}: {}",
                    error.line, error.column, error.message
                );
            }
            Err(ExitCode::FAILURE)
        }
    }
}

fn load_cfg(path: &str) -> Result<(String, axle_cfg::CfgProgram), ExitCode> {
    let (source, program, type_info) = load_checked(path)?;

    let ir = match axle_ir::lower(&program, &type_info) {
        Ok(ir) => ir,
        Err(error) => {
            eprintln!(
                "axle: IR lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            return Err(ExitCode::FAILURE);
        }
    };

    match axle_cfg::lower(&ir) {
        Ok(cfg) => Ok((source, cfg)),
        Err(error) => {
            eprintln!(
                "axle: CFG lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            Err(ExitCode::FAILURE)
        }
    }
}

// ---------------------------------------------------------------------------
// `axle test`
// ---------------------------------------------------------------------------

/// Cases live in a directory of `<name>.axl` files. An optional `<name>.stdout`
/// file is compared byte-for-byte against the program's standard output, and an
/// optional `<name>.exit` file holds the expected process exit code (default 0).
///
/// When `qbe` or a C compiler is unavailable the harness still runs every
/// compiler stage and reports the case as passing with `(static only)`.
fn test_cases(argument: Option<&str>) -> ExitCode {
    let directory = match resolve_test_directory(argument) {
        Ok(directory) => directory,
        Err(message) => {
            eprintln!("axle: {message}");
            return ExitCode::FAILURE;
        }
    };

    let cases = match collect_cases(&directory) {
        Ok(cases) => cases,
        Err(message) => {
            eprintln!("axle: {message}");
            return ExitCode::FAILURE;
        }
    };

    if cases.is_empty() {
        eprintln!(
            "axle: no .axl test cases found in '{}'",
            directory.display()
        );
        return ExitCode::FAILURE;
    }

    let toolchain = Toolchain::detect();
    match &toolchain {
        Toolchain::Ready { .. } => {}
        Toolchain::Missing(tool) => {
            eprintln!(
                "axle: `{tool}` was not found on PATH; running static checks only (install qbe and a C compiler to execute programs)"
            );
        }
    }

    println!(
        "running {} test(s) from {}",
        cases.len(),
        directory.display()
    );

    let mut passed = 0;
    let mut failed = 0;

    for path in &cases {
        let name = case_name(path);
        match run_case(path, &toolchain) {
            Ok(runtime) => {
                passed += 1;
                if runtime {
                    println!("test {name} ... ok");
                } else {
                    println!("test {name} ... ok (static only)");
                }
            }
            Err(message) => {
                failed += 1;
                println!("test {name} ... FAILED");
                for line in message.lines() {
                    println!("    {line}");
                }
            }
        }
    }

    println!();
    if failed == 0 {
        println!("test result: ok. {passed} passed; 0 failed");
        ExitCode::SUCCESS
    } else {
        println!("test result: FAILED. {passed} passed; {failed} failed");
        ExitCode::FAILURE
    }
}

fn resolve_test_directory(argument: Option<&str>) -> Result<PathBuf, String> {
    if let Some(argument) = argument {
        let directory = PathBuf::from(argument);
        if directory.is_dir() {
            return Ok(directory);
        }
        return Err(format!(
            "test directory '{}' does not exist",
            directory.display()
        ));
    }

    for candidate in ["tests/cases", "../tests/cases"] {
        let directory = PathBuf::from(candidate);
        if directory.is_dir() {
            return Ok(directory);
        }
    }

    Err("could not find tests/cases; pass a directory explicitly".to_owned())
}

fn collect_cases(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(directory)
        .map_err(|error| format!("could not read '{}': {error}", directory.display()))?;

    let mut cases = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("could not read an entry: {error}"))?;
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "axl") {
            cases.push(path);
        }
    }
    cases.sort();
    Ok(cases)
}

fn case_name(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

fn run_case(path: &Path, toolchain: &Toolchain) -> Result<bool, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("could not read '{}': {error}", path.display()))?;

    let qbe = compile_to_qbe(&source).map_err(|error| format!("{}: {error}", path.display()))?;

    let Toolchain::Ready { qbe: qbe_bin, cc } = toolchain else {
        return Ok(false);
    };

    let expected_stdout = read_optional(&path.with_extension("stdout"))?;
    let expected_exit = read_optional(&path.with_extension("exit"))?
        .map(|bytes| {
            String::from_utf8_lossy(&bytes)
                .trim()
                .parse::<i32>()
                .map_err(|_| {
                    format!(
                        "'{}' is not a valid exit code",
                        path.with_extension("exit").display()
                    )
                })
        })
        .transpose()?
        .unwrap_or(0);

    let directory = temp_directory(path)?;
    let result = execute_case(
        &directory,
        &qbe,
        qbe_bin,
        cc,
        expected_stdout.as_deref().unwrap_or(&[]),
        expected_exit,
    );
    let _ = fs::remove_dir_all(&directory);
    result.map(|()| true)
}

fn compile_to_qbe(source: &str) -> Result<String, String> {
    let program = axle_parser::parse(source)
        .map_err(|error| format!("{}:{}: parse error: {error}", error.line, error.column))?;
    let type_info = axle_types::check(&program, source).map_err(|errors| {
        errors
            .iter()
            .map(|error| format!("{}:{}: {}", error.line, error.column, error.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let ir = axle_ir::lower(&program, &type_info).map_err(|error| {
        format!(
            "IR lowering failed at byte {}: {}",
            error.span.offset, error.message
        )
    })?;
    let cfg = axle_cfg::lower(&ir).map_err(|error| {
        format!(
            "CFG lowering failed at byte {}: {}",
            error.span.offset, error.message
        )
    })?;
    let optimized = axle_opt::optimize(&cfg, source).map_err(|error| {
        format!(
            "optimization failed at byte {}: {}",
            error.span.offset, error.message
        )
    })?;
    axle_codegen::emit_qbe(&optimized.program, source).map_err(|error| {
        format!(
            "QBE codegen failed at byte {}: {}",
            error.span.offset, error.message
        )
    })
}

fn execute_case(
    directory: &Path,
    qbe: &str,
    qbe_bin: &str,
    cc: &str,
    expected_stdout: &[u8],
    expected_exit: i32,
) -> Result<(), String> {
    let ssa = directory.join("program.ssa");
    let asm = directory.join("program.s");
    let runtime = directory.join("axle_runtime.c");
    let executable = directory.join("program");

    fs::write(&ssa, qbe)
        .map_err(|error| format!("could not write '{}': {error}", ssa.display()))?;
    fs::write(&runtime, AXLE_RUNTIME_C)
        .map_err(|error| format!("could not write '{}': {error}", runtime.display()))?;

    run_tool(
        qbe_bin,
        &[
            "-t".to_owned(),
            "amd64_sysv".to_owned(),
            "-o".to_owned(),
            asm.display().to_string(),
            ssa.display().to_string(),
        ],
    )?;

    run_tool(
        cc,
        &[
            asm.display().to_string(),
            runtime.display().to_string(),
            "-o".to_owned(),
            executable.display().to_string(),
        ],
    )?;

    let output = Command::new(&executable)
        .output()
        .map_err(|error| format!("could not run '{}': {error}", executable.display()))?;

    if output.stdout != expected_stdout {
        return Err(format!(
            "standard output mismatch\n  expected: {}\n  actual:   {}",
            display_bytes(expected_stdout),
            display_bytes(&output.stdout),
        ));
    }

    let actual_exit = output
        .status
        .code()
        .ok_or_else(|| "program terminated by a signal".to_owned())?;
    if actual_exit != expected_exit {
        return Err(format!(
            "exit code mismatch: expected {expected_exit}, got {actual_exit}"
        ));
    }

    Ok(())
}

fn run_tool(tool: &str, arguments: &[String]) -> Result<(), String> {
    let output = Command::new(tool)
        .args(arguments)
        .output()
        .map_err(|error| format!("could not run `{tool}`: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "`{tool}` exited with {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("could not read '{}': {error}", path.display())),
    }
}

fn temp_directory(case: &Path) -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name: String = case_name(case)
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .collect();
    let directory = env::temp_dir().join(format!(
        "axle-test-{}-{sequence}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create '{}': {error}", directory.display()))?;
    Ok(directory)
}

fn display_bytes(bytes: &[u8]) -> String {
    format!("{:?}", String::from_utf8_lossy(bytes))
}

enum Toolchain {
    Ready { qbe: String, cc: String },
    Missing(&'static str),
}

impl Toolchain {
    fn detect() -> Self {
        let qbe = env::var("AXLE_QBE").unwrap_or_else(|_| "qbe".to_owned());
        if !command_exists(&qbe) {
            return Self::Missing("qbe");
        }

        let cc = env::var("AXLE_CC")
            .or_else(|_| env::var("CC"))
            .unwrap_or_else(|_| "cc".to_owned());
        if !command_exists(&cc) {
            return Self::Missing("cc");
        }

        Self::Ready { qbe, cc }
    }
}

fn command_exists(command: &str) -> bool {
    Command::new(command)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_the_default_output_next_to_the_source() {
        assert_eq!(
            default_output_path("../examples/fizzbuzz.axl"),
            PathBuf::from("../examples/fizzbuzz")
        );
        assert_eq!(default_output_path("hello.axl"), PathBuf::from("hello"));
    }

    #[test]
    fn embeds_the_native_runtime_helper() {
        assert!(AXLE_RUNTIME_C.contains("axle_print_int"));
        assert!(AXLE_RUNTIME_C.contains("axle_print_string"));
        assert!(AXLE_RUNTIME_C.contains("axle_string_equal"));
    }

    #[test]
    fn compiles_a_program_through_every_stage_before_running_it() {
        let qbe = compile_to_qbe("fn main() -> int { return 1 + 2; }")
            .expect("the full pipeline should succeed");
        assert!(qbe.contains("copy 3"));
        assert!(!qbe.contains(" =l add "));
    }
}
