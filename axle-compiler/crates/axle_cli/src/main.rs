use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

mod semver;
use semver::{SemVer, VersionConstraint};

/// The runtime is embedded so `axle test` and `axle build` work from any
/// working directory.
const AXLE_RUNTIME_C: &str = include_str!("../../../runtime/axle_runtime.c");
const AXLE_RUNTIME_H: &str = include_str!("../../../runtime/axle_runtime.h");
const AXLE_HTTP_C: &str = include_str!("../../../runtime/axle_http.c");
const AXLE_HTTP_H: &str = include_str!("../../../runtime/axle_http.h");
const AXLE_STDLIB_C: &str = include_str!("../../../runtime/axle_stdlib.c");
const AXLE_STDLIB_H: &str = include_str!("../../../runtime/axle_stdlib.h");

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
        [_, command] if command == "init" => init_package("."),
        [_, command, path] if command == "init" => init_package(path),
        [_, command, path] if command == "parse" => parse_file(path),
        [_, command, path] if command == "lex" || command == "tokens" => lex_file(path),
        [_, command, path] if command == "check" => check_file(path),
        [_, command, path] if command == "ir" => ir_file(path),
        [_, command, path] if command == "cfg" => cfg_file(path),
        [_, command, path] if command == "opt" || command == "optimize" => opt_file(path),
        [_, command, path] if command == "qbe" => qbe_file(path),
        [_, command, path] if command == "c" || command == "emit-c" => c_file(path),
        [_, command, path] if command == "debug-build" => debug_build_file(path, None),
        [_, command, path, flag, output] if command == "debug-build" && flag == "-o" => {
            debug_build_file(path, Some(output))
        }
        [_, command, path] if command == "build" => build_file(path, None),
        [_, command, path, flag, output] if command == "build" && flag == "-o" => {
            build_file(path, Some(output))
        }
        [_, command, path, flag] if command == "build" && (flag == "--debug" || flag == "--release") => {
            if flag == "--debug" {
                env::set_var("AXLE_DEBUG", "1");
                env::set_var("AXLE_OPT", "0");
            } else {
                env::set_var("AXLE_OPT", "2");
            }
            build_file(path, None)
        }
        [_, command, path] if command == "fmt" || command == "format" => format_file(path),
        [_, command] if command == "lock" => lock_file("."),
        [_, command, path] if command == "lock" => lock_file(path),
        [_, command] if command == "lsp" => lsp_main(),
        [_, command, path] if command == "fuzz" => fuzz_file(path, DEFAULT_FUZZ_ITERATIONS),
        [_, command, path, count] if command == "fuzz" => {
            match parse_positive_count(count, "fuzz iterations") {
                Ok(iterations) => fuzz_file(path, iterations),
                Err(message) => {
                    eprintln!("axle: {message}");
                    ExitCode::FAILURE
                }
            }
        }
        [_, command, path] if command == "bench" => bench_file(path, DEFAULT_BENCH_PASSES),
        [_, command, path, passes] if command == "bench" => {
            match parse_positive_count(passes, "benchmark passes") {
                Ok(passes) => bench_file(path, passes),
                Err(message) => {
                    eprintln!("axle: {message}");
                    ExitCode::FAILURE
                }
            }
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
         \x20 parse <path>              Parse a file or package directory\n\
         \x20 lex <path>                Print the token stream for a source file\n\
         \x20 check <path>              Type-check a file or package\n\
         \x20 ir <path>                 Print the typed IR\n\
         \x20 cfg <path>                Print the unoptimized CFG\n\
         \x20 opt <path>                Print the optimized CFG\n\
         \x20 qbe <path>                Emit optimized QBE IL\n\
         \x20 c <path>                  Emit the own native C backend\n\
         \x20 build <path> [-o p]       Compile and link a native executable\n\
         \x20 debug-build <path> [-o p] Build a source-debuggable scalar executable\n\
         \x20 fmt <path>               Format an Axle source file\n\
         \x20 init [path]              Create an Axle package\n\
         \x20 lock [path]              Generate or verify axle.lock\n\
         \x20 lsp                       Start the JSON-RPC language server\n\
         \x20 fuzz <path> [n]          Run n bounded deterministic pipeline mutations\n\
         \x20 bench <path> [n]         Time n repeated check passes\n\
         \x20 test [dir]                Compile and run .axl test cases"
    );
}

fn init_package(path: &str) -> ExitCode {
    let root = Path::new(path);
    if let Err(error) = fs::create_dir_all(root.join("src")) {
        eprintln!("axle: could not create package directories: {error}");
        return ExitCode::FAILURE;
    }
    let name = root.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("axle-package");
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\n"
    );
    if let Err(error) = fs::write(root.join("axle.toml"), manifest) {
        eprintln!("axle: could not write axle.toml: {error}");
        return ExitCode::FAILURE;
    }
    let main = root.join("src/main.axl");
    if !main.exists()
        && fs::write(&main, "fn main() -> int {\n    return 0;\n}\n").is_err()
    {
        eprintln!("axle: could not write {}", main.display());
        return ExitCode::FAILURE;
    }
    println!("Initialized Axle package at {}", root.display());
    ExitCode::SUCCESS
}

fn format_file(path: &str) -> ExitCode {
    let source_path = Path::new(path);
    let source = match fs::read_to_string(source_path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("axle: could not read '{}': {error}", source_path.display());
            return ExitCode::FAILURE;
        }
    };
    let formatted = format_axle_source(&source);
    match fs::write(source_path, formatted) {
        Ok(_) => {
            println!("Formatted {}", source_path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("axle: could not write '{}': {error}", source_path.display());
            ExitCode::FAILURE
        }
    }
}

fn format_axle_source(source: &str) -> String {
    let mut output = String::new();
    let mut indent = 0usize;
    let mut line = String::new();
    for character in source.chars() {
        match character {
            '{' => {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    if !output.is_empty() && !output.ends_with('\n') {
                        output.push('\n');
                    }
                    output.push_str(&"    ".repeat(indent));
                    output.push_str(trimmed);
                    output.push('\n');
                }
                output.push_str(&"    ".repeat(indent));
                output.push_str("{\n");
                indent += 1;
                line.clear();
            }
            '}' => {
                if !line.trim().is_empty() {
                    output.push_str(&"    ".repeat(indent));
                    output.push_str(line.trim());
                    output.push('\n');
                    line.clear();
                }
                indent = indent.saturating_sub(1);
                output.push_str(&"    ".repeat(indent));
                output.push_str("}\n");
            }
            ';' => {
                line.push(';');
                output.push_str(&"    ".repeat(indent));
                output.push_str(line.trim());
                output.push('\n');
                line.clear();
            }
            '\n' => {
                if !line.trim().is_empty() {
                    output.push_str(&"    ".repeat(indent));
                    output.push_str(line.trim());
                    output.push('\n');
                    line.clear();
                }
            }
            _ => line.push(character),
        }
    }
    if !line.trim().is_empty() {
        output.push_str(&"    ".repeat(indent));
        output.push_str(line.trim());
        output.push('\n');
    }
    output
}

fn simple_hash(path: &Path) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    if let Ok(contents) = fs::read(path) {
        for byte in contents {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash
}

fn lock_file(path: &str) -> ExitCode {
    let root = Path::new(path);
    let root = if root.is_dir() {
        root
    } else if root.file_name().is_some_and(|name| name == "axle.toml") {
        root.parent().unwrap_or_else(|| Path::new("."))
    } else {
        root
    };
    match write_lockfile(root) {
        Ok(lock_path) => {
            println!("Locked {}", lock_path.display());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("axle: {message}");
            ExitCode::FAILURE
        }
    }
}

fn write_lockfile(root: &Path) -> Result<PathBuf, String> {
    let manifest_path = root.join("axle.toml");
    let contents = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("could not read '{}': {error}", manifest_path.display()))?;
    let manifest = parse_package_manifest(&manifest_path, &contents)?;
    let resolved = resolve_dependency_graph(&manifest)?;
    let mut lock = String::from("# Generated by Axle. Do not edit.\n");
    for dependency in resolved {
        let key = if is_identifier(&dependency.key) {
            dependency.key
        } else {
            format!("\"{}\"", dependency.key)
        };
        lock.push_str(&format!(
            "{} = {{ path = \"{}\", version = \"{}\", hash = \"{:016x}\" }}\n",
            key,
            dependency.path.display(),
            dependency.version,
            dependency.hash
        ));
    }
    let lock_path = root.join("axle.lock");
    fs::write(&lock_path, lock)
        .map_err(|error| format!("could not write '{}': {error}", lock_path.display()))?;
    Ok(lock_path)
}

fn read_lsp_message() -> Option<(String, usize)> {
    use std::io::{BufRead, Read};
    let stdin = std::io::stdin();
    let mut handle = stdin.lock();
    let mut content_length = None;
    loop {
        let mut line = String::new();
        if handle.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            content_length = value.parse().ok();
        }
    }
    let length = content_length?;
    let mut body = vec![0u8; length];
    handle.read_exact(&mut body).ok()?;
    let body = String::from_utf8(body).ok()?;
    let id = body.find("\"id\":").and_then(|start| {
        body[start + 5..].chars()
            .take_while(|character| character.is_ascii_digit())
            .collect::<String>()
            .parse::<usize>()
            .ok()
    }).unwrap_or(0);
    Some((body, id))
}

fn write_lsp_message(body: &str) {
    use std::io::{Write, stdout};
    let mut stdout = stdout().lock();
    write!(stdout, "Content-Length: {}\r\n\r\n{}", body.len(), body)
        .expect("stdout should accept JSON-RPC");
    stdout.flush().ok();
}

fn lsp_main() -> ExitCode {
    while let Some((body, id)) = read_lsp_message() {
        if body.contains("\"method\":\"initialize\"") || body.contains("\"method\": \"initialize\"") {
            write_lsp_message(&format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{\"capabilities\":{{\"documentFormattingProvider\":true,\"textDocumentSync\":1}}}}}}",
                id
            ));
        } else if body.contains("\"method\":\"shutdown\"") {
            write_lsp_message(&format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":null}}",
                id
            ));
        } else if body.contains("\"method\":\"exit\"") {
            break;
        }
    }
    ExitCode::SUCCESS
}

const DEFAULT_FUZZ_ITERATIONS: u32 = 1000;
const DEFAULT_BENCH_PASSES: u32 = 20;

fn parse_positive_count(text: &str, label: &str) -> Result<u32, String> {
    match text.parse::<u32>() {
        Ok(count) if count > 0 => Ok(count),
        _ => Err(format!("{label} must be a positive integer, found `{text}`")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FuzzOutcome {
    Rejected,
    Parsed,
    TypeChecked,
    Validated,
}

fn fuzz_mutation(source: &str, iteration: u32) -> String {
    const REPLACEMENTS: &[char] = &[
        '{', '}', '(', ')', '[', ']', ';', '=', ',', ':', '.', '"', '@', '!', '+', '-', '0', 'a',
    ];
    if iteration % 8 == 7 {
        return format!("{source}\n");
    }
    let characters: Vec<char> = source.chars().collect();
    let replacement = REPLACEMENTS[(iteration as usize) % REPLACEMENTS.len()];
    let position = if characters.is_empty() {
        0
    } else {
        (iteration as usize).wrapping_mul(31).wrapping_add(7) % characters.len()
    };
    let mut mutated = String::with_capacity(source.len() + 1);
    match iteration % 4 {
        0 => {
            for (index, character) in characters.iter().enumerate() {
                mutated.push(if index == position {
                    replacement
                } else {
                    *character
                });
            }
            if characters.is_empty() {
                mutated.push(replacement);
            }
        }
        1 => {
            for (index, character) in characters.iter().enumerate() {
                if index != position {
                    mutated.push(*character);
                }
            }
        }
        2 => {
            for (index, character) in characters.iter().enumerate() {
                if index == position {
                    mutated.push(replacement);
                }
                mutated.push(*character);
            }
            if characters.is_empty() {
                mutated.push(replacement);
            }
        }
        _ => {
            for (index, character) in characters.iter().enumerate() {
                mutated.push(*character);
                if index == position {
                    mutated.push(replacement);
                }
            }
            if characters.is_empty() {
                mutated.push(replacement);
            }
        }
    }
    mutated
}

fn fuzz_outcome(source: &str) -> FuzzOutcome {
    let Ok(program) = axle_parser::parse(source) else {
        return FuzzOutcome::Rejected;
    };
    let Ok(type_info) = axle_types::check(&program, source) else {
        return FuzzOutcome::Parsed;
    };
    let Ok(ir) = axle_ir::lower(&program, &type_info) else {
        return FuzzOutcome::TypeChecked;
    };
    let Ok(cfg) = axle_cfg::lower(&ir) else {
        return FuzzOutcome::TypeChecked;
    };
    let Ok(optimized) = axle_opt::optimize(&cfg, source) else {
        return FuzzOutcome::TypeChecked;
    };
    if axle_codegen::emit_qbe(&optimized.program, source).is_err() {
        return FuzzOutcome::TypeChecked;
    }
    FuzzOutcome::Validated
}

fn fuzz_file(path: &str, iterations: u32) -> ExitCode {
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("axle: could not read '{}': {error}", path);
            return ExitCode::FAILURE;
        }
    };
    let mut parsed = 0_u32;
    let mut type_checked = 0_u32;
    let mut validated = 0_u32;
    for iteration in 0..iterations {
        let mutated = fuzz_mutation(&source, iteration);
        let outcome = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            fuzz_outcome(&mutated)
        })) {
            Ok(outcome) => outcome,
            Err(_) => {
                eprintln!(
                    "axle: fuzz iteration {iteration} panicked while processing `{path}`"
                );
                return ExitCode::FAILURE;
            }
        };
        if outcome >= FuzzOutcome::Parsed {
            parsed += 1;
        }
        if outcome >= FuzzOutcome::TypeChecked {
            type_checked += 1;
        }
        if outcome == FuzzOutcome::Validated {
            validated += 1;
        }
    }
    println!(
        "Fuzzed {iterations} bounded mutations of {path}: {parsed} parsed, {type_checked} type-checked, {validated} pipeline-validated"
    );
    ExitCode::SUCCESS
}

fn format_benchmark(path: &str, passes: u32, durations: &[std::time::Duration]) -> String {
    let total_ms: f64 = durations.iter().map(|duration| duration.as_secs_f64()).sum::<f64>() * 1000.0;
    let average_ms = if durations.is_empty() {
        0.0
    } else {
        total_ms / durations.len() as f64
    };
    let min_ms = durations
        .iter()
        .min()
        .map_or(0.0, |duration| duration.as_secs_f64() * 1000.0);
    let max_ms = durations
        .iter()
        .max()
        .map_or(0.0, |duration| duration.as_secs_f64() * 1000.0);
    format!(
        "Benchmark: {passes} check passes of {path} in {total_ms:.3} ms (avg {average_ms:.3} ms, min {min_ms:.3} ms, max {max_ms:.3} ms)"
    )
}

fn bench_file(path: &str, passes: u32) -> ExitCode {
    if let Err(status) = load_checked(path) {
        return status;
    }
    let mut durations = Vec::with_capacity(passes as usize);
    for _ in 0..passes {
        let start = std::time::Instant::now();
        if let Err(status) = load_checked(path) {
            return status;
        }
        durations.push(start.elapsed());
    }
    println!("{}", format_benchmark(path, passes, &durations));
    ExitCode::SUCCESS
}

fn c_file(path: &str) -> ExitCode {
    let (unit, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };
    let optimized = match axle_opt::optimize(&cfg, &unit.code) {
        Ok(optimized) => optimized.program,
        Err(error) => {
            eprintln!("axle: optimization failed at byte {}: {}", error.span.offset, error.message);
            return ExitCode::FAILURE;
        }
    };
    match axle_codegen::emit_c(&optimized, &unit.code) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("axle: native backend failed at byte {}: {}", error.span.offset, error.message);
            ExitCode::FAILURE
        }
    }
}

fn debug_build_file(path: &str, output: Option<&str>) -> ExitCode {
    let (unit, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };
    if unit.segments.len() != 1 {
        eprintln!(
            "axle: source-level debug builds currently support one source file without imports"
        );
        return ExitCode::FAILURE;
    }

    let source_path = match unit.segments[0].path.canonicalize() {
        Ok(path) => path,
        Err(error) => {
            eprintln!(
                "axle: could not resolve source path '{}': {error}",
                unit.segments[0].path.display()
            );
            return ExitCode::FAILURE;
        }
    };
    let generated = match axle_codegen::emit_c_with_source_path(
        &cfg,
        &unit.code,
        &source_path.to_string_lossy(),
    ) {
        Ok(generated) => generated,
        Err(error) => {
            let (file, line, column) = unit.location(error.span.offset);
            eprintln!(
                "axle: {file}:{line}:{column}: debug backend failed: {}",
                error.message
            );
            return ExitCode::FAILURE;
        }
    };

    let output_path = output.map_or_else(
        || default_output_path(path).with_extension("debug"),
        PathBuf::from,
    );
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(error) = fs::create_dir_all(parent) {
                eprintln!(
                    "axle: could not create output directory '{}': {error}",
                    parent.display()
                );
                return ExitCode::FAILURE;
            }
        }
    }

    let directory = match build_temp_directory() {
        Ok(directory) => directory,
        Err(error) => {
            eprintln!("axle: debug build failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let generated_path = directory.join("axle_debug.c");
    let result = (|| {
        fs::write(&generated_path, generated)
            .map_err(|error| format!("could not write debug C source: {error}"))?;
        let compiler = env::var("AXLE_CC")
            .or_else(|_| env::var("CC"))
            .unwrap_or_else(|_| "cc".to_owned());
        run_tool(
            &compiler,
            &[
                "-g".to_owned(),
                "-O0".to_owned(),
                "-fno-omit-frame-pointer".to_owned(),
                generated_path.display().to_string(),
                "-o".to_owned(),
                output_path.display().to_string(),
            ],
        )
    })();
    let _ = fs::remove_dir_all(&directory);

    match result {
        Ok(()) => {
            println!("Built debug executable {}", output_path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("axle: debug build failed: {error}");
            ExitCode::FAILURE
        }
    }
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

fn lex_file(path: &str) -> ExitCode {
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("axle: could not read {path}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let tokens = axle_lexer::lex(&source);
    print!("{}", render_tokens(&source, &tokens));

    match tokens.iter().find(|token| is_lexical_error(token.kind)) {
        Some(token) => {
            eprintln!(
                "axle: {path}:{}:{}: lexical error: {:?}",
                token.line, token.column, token.kind
            );
            ExitCode::FAILURE
        }
        None => ExitCode::SUCCESS,
    }
}

fn render_tokens(source: &str, tokens: &[axle_lexer::Token]) -> String {
    let mut output = String::new();
    for token in tokens {
        output.push_str(&format!(
            "{}:{}\t{:?}\t{}\n",
            token.line,
            token.column,
            token.kind,
            token.text(source).escape_default()
        ));
    }
    output
}

fn is_lexical_error(kind: axle_lexer::TokenKind) -> bool {
    matches!(
        kind,
        axle_lexer::TokenKind::UnknownCharacter | axle_lexer::TokenKind::UnterminatedString
    )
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
    let (unit, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };

    match axle_opt::optimize(&cfg, &unit.code) {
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
    let (unit, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };

    let optimized = match axle_opt::optimize(&cfg, &unit.code) {
        Ok(optimized) => optimized.program,
        Err(error) => {
            eprintln!(
                "axle: optimization failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };

    match axle_codegen::emit_qbe_modules(&optimized, &unit.code, &unit.modules) {
        Ok(modules) => {
            for module in modules {
                print!("{module}");
            }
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
    let (unit, cfg) = match load_cfg(path) {
        Ok(loaded) => loaded,
        Err(status) => return status,
    };
    let root = unit.modules.iter().find(|module| module.name.is_empty());
    let has_main = cfg.functions.iter().any(|function| {
        let is_root_function = root.is_some_and(|module| {
            function.name.offset >= module.start && function.name.offset < module.end
        });
        let end = function.name.offset + function.name.length;
        is_root_function
            && unit
                .code
                .get(function.name.offset..end)
                .is_some_and(|name| name == "main")
    });
    if !has_main {
        eprintln!("axle: build failed: source must define `fn main() -> int`");
        return ExitCode::FAILURE;
    }

    let optimized = match axle_opt::optimize(&cfg, &unit.code) {
        Ok(optimized) => optimized.program,
        Err(error) => {
            eprintln!(
                "axle: optimization failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };

    let qbe_modules = match axle_codegen::emit_qbe_modules(&optimized, &unit.code, &unit.modules) {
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
    let cache_root = build_cache_root(path, &output_path);
    match link_native_modules(&qbe_modules, &output_path, &cache_root) {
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
    let package_root = if path.is_dir() {
        Some(path)
    } else if path.file_name().is_some_and(|name| name == "axle.toml") {
        path.parent()
    } else {
        None
    };
    if let Some(root) = package_root {
        let package_name = root
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("axle"));
        return root.join("target").join(package_name);
    }
    let directory = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .unwrap_or_else(|| std::ffi::OsStr::new("axle"));
    directory.join(stem)
}

fn build_cache_root(source_path: &str, output_path: &Path) -> PathBuf {
    let path = Path::new(source_path);
    let package_root = if path.is_dir() {
        Some(path.to_path_buf())
    } else if path.file_name().is_some_and(|name| name == "axle.toml") {
        path.parent().map(Path::to_path_buf)
    } else {
        None
    };
    if let Some(root) = package_root {
        return root.join("target").join("axle-cache");
    }
    let absolute = if output_path.is_absolute() {
        output_path.to_path_buf()
    } else {
        env::current_dir()
            .unwrap_or_default()
            .join(output_path)
    };
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in absolute.to_string_lossy().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    env::temp_dir()
        .join("axle-cache")
        .join(format!("{hash:016x}"))
}

fn module_cache_key(module: &str, qbe: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for bytes in [
        b"axle-qbe-cache-v1".as_slice(),
        module.as_bytes(),
        b"\0".as_slice(),
        qbe.as_bytes(),
        b"\0amd64_sysv".as_slice(),
    ] {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash
}

fn compile_module_assembly(
    cache_root: Option<&Path>,
    cache_key: u64,
    module: &str,
    qbe: &str,
    directory: &Path,
    index: usize,
) -> Result<PathBuf, String> {
    let cached_path = cache_root.map(|root| root.join(format!("{cache_key:016x}.s")));
    if let Some(path) = &cached_path {
        if fs::metadata(path).is_ok_and(|metadata| metadata.len() > 0) {
            return Ok(path.clone());
        }
    }
    let il_path = directory.join(format!("module_{index}.ssa"));
    let assembly_path = directory.join(format!("module_{index}.s"));
    fs::write(&il_path, module)
        .map_err(|error| format!("could not write temporary QBE IL: {error}"))?;
    run_tool(
        qbe,
        &[
            "-t".to_owned(),
            "amd64_sysv".to_owned(),
            "-o".to_owned(),
            assembly_path.display().to_string(),
            il_path.display().to_string(),
        ],
    )
    .map_err(|error| format!("{error}\ninstall QBE or set AXLE_QBE"))?;
    if let (Some(root), Some(cached)) = (cache_root, cached_path) {
        if fs::create_dir_all(root).is_ok() {
            let staging = root.join(format!("{cache_key:016x}.{}.tmp", std::process::id()));
            if fs::copy(&assembly_path, &staging).is_ok()
                && fs::rename(&staging, &cached).is_err()
            {
                let _ = fs::remove_file(&staging);
            }
        }
    }
    Ok(assembly_path)
}

fn link_native_modules(
    qbe_modules: &[String],
    output_path: &Path,
    cache_root: &Path,
) -> Result<(), String> {
    let qbe = env::var("AXLE_QBE").unwrap_or_else(|_| "qbe".to_owned());
    let compiler = env::var("AXLE_CC")
        .or_else(|_| env::var("CC"))
        .unwrap_or_else(|_| "cc".to_owned());
    let cache_root = if env::var_os("AXLE_NO_CACHE").is_some() {
        None
    } else {
        Some(cache_root)
    };

    let directory = build_temp_directory()?;
    let runtime_path = directory.join("axle_runtime.c");
    let runtime_header_path = directory.join("axle_runtime.h");
    let http_path = directory.join("axle_http.c");
    let http_header_path = directory.join("axle_http.h");
    let stdlib_path = directory.join("axle_stdlib.c");
    let stdlib_header_path = directory.join("axle_stdlib.h");

    let result = (|| {
        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|error| {
                    format!(
                        "could not create output directory '{}': {error}",
                        parent.display()
                    )
                })?;
            }
        }
        fs::write(&runtime_path, AXLE_RUNTIME_C)
            .map_err(|error| format!("could not write temporary runtime source: {error}"))?;
        fs::write(&runtime_header_path, AXLE_RUNTIME_H)
            .map_err(|error| format!("could not write temporary runtime header: {error}"))?;
        fs::write(&http_path, AXLE_HTTP_C)
            .map_err(|error| format!("could not write temporary HTTP runtime source: {error}"))?;
        fs::write(&http_header_path, AXLE_HTTP_H)
            .map_err(|error| format!("could not write temporary HTTP runtime header: {error}"))?;
        fs::write(&stdlib_path, AXLE_STDLIB_C)
            .map_err(|error| format!("could not write temporary standard library source: {error}"))?;
        fs::write(&stdlib_header_path, AXLE_STDLIB_H)
            .map_err(|error| format!("could not write temporary standard library header: {error}"))?;

        let mut compiler_arguments = Vec::new();
        let mut assembly_count = 0;
        for (index, module) in qbe_modules.iter().enumerate() {
            let contains_code = module.contains("function ") || module.contains("data ");
            if !contains_code {
                continue;
            }
            let cache_key = module_cache_key(module, &qbe);
            let assembly_path = compile_module_assembly(
                cache_root,
                cache_key,
                module,
                &qbe,
                &directory,
                index,
            )?;
            compiler_arguments.push(assembly_path.display().to_string());
            assembly_count += 1;
        }
        if assembly_count == 0 {
            return Err("no QBE module contained code".to_owned());
        }
        if env::var("AXLE_DEBUG").is_ok() {
            compiler_arguments.push("-g".to_owned());
        }
        let optimization = env::var("AXLE_OPT").unwrap_or_else(|_| "2".to_owned());
        if optimization.chars().all(|character| character.is_ascii_digit()) {
            compiler_arguments.push(format!("-O{optimization}"));
        }
        if let Ok(target) = env::var("AXLE_TARGET") {
            if matches!(
                target.as_str(),
                "x86_64-linux"
            ) {
                compiler_arguments.push("-DAXLE_TARGET_X86_64".to_owned());
            } else {
                return Err(format!("unsupported Axle target `{target}`"));
            }
        }
        compiler_arguments.extend([
            runtime_path.display().to_string(),
            http_path.display().to_string(),
            stdlib_path.display().to_string(),
            "-o".to_owned(),
            output_path.display().to_string(),
        ]);
        run_tool(&compiler, &compiler_arguments)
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

fn load_program(path: &str) -> Result<(SourceUnit, axle_parser::Program), ExitCode> {
    let unit = match build_source_unit(Path::new(path)) {
        Ok(unit) => unit,
        Err(message) => {
            eprintln!("axle: {message}");
            return Err(ExitCode::FAILURE);
        }
    };

    match axle_parser::parse(&unit.code) {
        Ok(program) => Ok((unit, program)),
        Err(error) => {
            let (file, line, column) = unit.location(error.span.offset);
            eprintln!("axle: {file}:{line}:{column}: {error}");
            Err(ExitCode::FAILURE)
        }
    }
}

fn load_checked(
    path: &str,
) -> Result<(SourceUnit, axle_parser::Program, axle_types::TypeInfo), ExitCode> {
    let (unit, program) = load_program(path)?;

    match axle_types::check_with_modules(&program, &unit.code, &unit.modules) {
        Ok(type_info) => Ok((unit, program, type_info)),
        Err(errors) => {
            for error in errors {
                let (file, line, column) = unit.location(error.span.offset);
                eprintln!("axle: {file}:{line}:{column}: {}", error.message);
            }
            Err(ExitCode::FAILURE)
        }
    }
}

fn load_cfg(path: &str) -> Result<(SourceUnit, axle_cfg::CfgProgram), ExitCode> {
    let (unit, program, type_info) = load_checked(path)?;

    let ir = match axle_ir::lower(&program, &type_info) {
        Ok(ir) => ir,
        Err(error) => {
            report_located(
                &unit,
                error.span.offset,
                "IR lowering failed",
                error.message,
            );
            return Err(ExitCode::FAILURE);
        }
    };

    match axle_cfg::lower(&ir) {
        Ok(cfg) => Ok((unit, cfg)),
        Err(error) => {
            report_located(
                &unit,
                error.span.offset,
                "CFG lowering failed",
                error.message,
            );
            Err(ExitCode::FAILURE)
        }
    }
}

fn report_located(unit: &SourceUnit, offset: usize, context: &str, message: &str) {
    let (file, line, column) = unit.location(offset);
    eprintln!("axle: {file}:{line}:{column}: {context}: {message}");
}

/// A loaded multi-file program. `code` is the concatenation of every source
/// file with `import` declarations blanked out; all compiler spans refer to it.
struct SourceUnit {
    code: String,
    segments: Vec<SourceSegment>,
    modules: Vec<axle_types::ModuleInfo>,
}

struct SourceSegment {
    start: usize,
    end: usize,
    path: PathBuf,
    text: String,
}

struct SourceFile {
    path: PathBuf,
    text: String,
    imports: Vec<axle_parser::Span>,
    module: axle_types::ModuleInfo,
}

impl SourceUnit {
    /// Maps an offset in the combined source back to a file, line, and column.
    fn location(&self, offset: usize) -> (String, usize, usize) {
        let Some(segment) = self
            .segments
            .iter()
            .find(|segment| offset >= segment.start && offset <= segment.end)
            .or_else(|| self.segments.last())
        else {
            return ("<unknown>".to_owned(), 1, 1);
        };

        let local = offset.saturating_sub(segment.start).min(segment.text.len());
        let prefix = &segment.text[..local];
        let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
        let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
        let column = segment.text[line_start..local].chars().count() + 1;
        (segment.path.display().to_string(), line, column)
    }
}

fn build_source_unit(path: &Path) -> Result<SourceUnit, String> {
    let path = source_entry(path)?;
    if let Some(manifest) = package_manifest_for(&path)? {
        resolve_dependency_graph(&manifest)?;
    }
    let mut visited = std::collections::HashMap::new();
    let mut files = Vec::new();
    collect_source_files(&path, String::new(), &mut visited, &mut files)?;

    let mut code = String::new();
    let mut segments = Vec::new();
    let mut modules = Vec::new();
    for file in files {
        let mut bytes = file.text.as_bytes().to_vec();
        for span in &file.imports {
            for byte in &mut bytes[span.offset..span.offset + span.length] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
        let blanked = String::from_utf8(bytes)
            .map_err(|_| format!("'{}' is not valid UTF-8", file.path.display()))?;
        let start = code.len();
        code.push_str(&blanked);
        let end = code.len();
        if !code.ends_with('\n') {
            code.push('\n');
        }
        segments.push(SourceSegment {
            start,
            end,
            path: file.path,
            text: file.text,
        });
        modules.push(axle_types::ModuleInfo {
            start,
            end,
            ..file.module
        });
    }

    Ok(SourceUnit {
        code,
        segments,
        modules,
    })
}

struct PackageManifest {
    root: PathBuf,
    version: SemVer,
    dependencies: std::collections::HashMap<String, Dependency>,
}

struct Dependency {
    path: PathBuf,
    constraint: Option<VersionConstraint>,
    line: usize,
}

struct RawDependency {
    path: Option<PathBuf>,
    constraint: Option<VersionConstraint>,
    line: usize,
}

enum ManifestSection {
    Package,
    Dependencies,
    Dependency(String),
}

fn source_entry(path: &Path) -> Result<PathBuf, String> {
    let root = if path.is_dir() {
        Some(path)
    } else if path.file_name().is_some_and(|name| name == "axle.toml") {
        path.parent()
    } else {
        None
    };
    let Some(root) = root else {
        return Ok(path.to_path_buf());
    };
    if !root.join("axle.toml").is_file() {
        return Err(format!("package '{}' is missing axle.toml", root.display()));
    }
    let main = root.join("src/main.axl");
    let library = root.join("src/lib.axl");
    if main.is_file() {
        Ok(main)
    } else if library.is_file() {
        Ok(library)
    } else {
        Err(format!(
            "package '{}' must contain src/main.axl or src/lib.axl",
            root.display()
        ))
    }
}

fn package_manifest_for(source: &Path) -> Result<Option<PackageManifest>, String> {
    let mut directory = source.parent();
    while let Some(candidate) = directory {
        let manifest_path = candidate.join("axle.toml");
        if manifest_path.is_file() {
            let contents = fs::read_to_string(&manifest_path).map_err(|error| {
                format!("could not read '{}': {error}", manifest_path.display())
            })?;
            return parse_package_manifest(&manifest_path, &contents).map(Some);
        }
        directory = candidate.parent();
    }
    Ok(None)
}

fn parse_package_manifest(path: &Path, contents: &str) -> Result<PackageManifest, String> {
    let root = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let mut package_name: Option<String> = None;
    let mut package_version: Option<SemVer> = None;
    let mut raw_dependencies: std::collections::HashMap<String, RawDependency> =
        std::collections::HashMap::new();
    let mut section: Option<ManifestSection> = None;
    for (line_index, raw_line) in contents.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = line[1..line.len() - 1].trim();
            if header == "package" {
                section = Some(ManifestSection::Package);
            } else if header == "dependencies" {
                section = Some(ManifestSection::Dependencies);
            } else if let Some(name) = header.strip_prefix("dependencies.") {
                let name = name.trim();
                if !is_identifier(name) {
                    return Err(format!(
                        "{}:{}: dependency name `{name}` must be an identifier",
                        path.display(),
                        line_number
                    ));
                }
                if raw_dependencies.contains_key(name) {
                    return Err(format!(
                        "{}:{}: duplicate dependency `{name}`",
                        path.display(),
                        line_number
                    ));
                }
                raw_dependencies.insert(
                    name.to_owned(),
                    RawDependency {
                        path: None,
                        constraint: None,
                        line: line_number,
                    },
                );
                section = Some(ManifestSection::Dependency(name.to_owned()));
            } else {
                return Err(format!(
                    "{}:{}: unsupported manifest section `{header}`",
                    path.display(),
                    line_number
                ));
            }
            continue;
        }
        let Some((key, raw_value)) = line.split_once('=') else {
            return Err(format!(
                "{}:{}: expected `key = \"value\"`",
                path.display(),
                line_number
            ));
        };
        let key = key.trim();
        let value = raw_value.trim();
        if key.is_empty() {
            return Err(format!(
                "{}:{}: expected `key = \"value\"`",
                path.display(),
                line_number
            ));
        }
        match &section {
            Some(ManifestSection::Package) => {
                let Some(text) = quoted_string(value) else {
                    return Err(format!(
                        "{}:{}: expected a quoted string value",
                        path.display(),
                        line_number
                    ));
                };
                if key == "name" {
                    package_name = Some(text.to_owned());
                } else if key == "version" {
                    if text.is_empty() {
                        return Err(format!(
                            "{}:{}: package version cannot be empty",
                            path.display(),
                            line_number
                        ));
                    }
                    let version = SemVer::parse(text).map_err(|message| {
                        format!("{}:{}: {message}", path.display(), line_number)
                    })?;
                    package_version = Some(version);
                }
            }
            Some(ManifestSection::Dependencies) => {
                if !is_identifier(key) {
                    return Err(format!(
                        "{}:{}: dependency name `{key}` must be an identifier",
                        path.display(),
                        line_number
                    ));
                }
                if raw_dependencies.contains_key(key) {
                    return Err(format!(
                        "{}:{}: duplicate dependency `{key}`",
                        path.display(),
                        line_number
                    ));
                }
                let raw = if value.starts_with('{') {
                    parse_inline_dependency(key, value, path, line_number, &root)?
                } else {
                    let Some(dependency_path) = quoted_string(value) else {
                        return Err(format!(
                            "{}:{}: expected a quoted path or inline dependency table",
                            path.display(),
                            line_number
                        ));
                    };
                    if dependency_path.is_empty() {
                        return Err(format!(
                            "{}:{}: dependency path cannot be empty",
                            path.display(),
                            line_number
                        ));
                    }
                    RawDependency {
                        path: Some(root.join(dependency_path)),
                        constraint: None,
                        line: line_number,
                    }
                };
                raw_dependencies.insert(key.to_owned(), raw);
            }
            Some(ManifestSection::Dependency(name)) => {
                let Some(raw) = raw_dependencies.get_mut(name) else {
                    return Err(format!(
                        "{}:{}: unknown dependency table `{name}`",
                        path.display(),
                        line_number
                    ));
                };
                let Some(text) = quoted_string(value) else {
                    return Err(format!(
                        "{}:{}: expected a quoted string value",
                        path.display(),
                        line_number
                    ));
                };
                match key {
                    "path" => {
                        if text.is_empty() {
                            return Err(format!(
                                "{}:{}: dependency path cannot be empty",
                                path.display(),
                                line_number
                            ));
                        }
                        if raw.path.is_some() {
                            return Err(format!(
                                "{}:{}: duplicate path for dependency `{name}`",
                                path.display(),
                                line_number
                            ));
                        }
                        raw.path = Some(root.join(text));
                    }
                    "version" => {
                        if raw.constraint.is_some() {
                            return Err(format!(
                                "{}:{}: duplicate version for dependency `{name}`",
                                path.display(),
                                line_number
                            ));
                        }
                        raw.constraint = Some(parse_dependency_constraint(
                            text,
                            path,
                            line_number,
                        )?);
                    }
                    other => {
                        return Err(format!(
                            "{}:{}: unsupported dependency key `{other}`",
                            path.display(),
                            line_number
                        ));
                    }
                }
            }
            None => {
                return Err(format!(
                    "{}:{}: entries must be inside [package] or [dependencies]",
                    path.display(),
                    line_number
                ));
            }
        }
    }
    let has_name = package_name
        .as_deref()
        .is_some_and(|name| !name.is_empty());
    if !has_name {
        return Err(format!(
            "{}: [package] must define non-empty `name` and `version` strings",
            path.display()
        ));
    }
    let Some(version) = package_version else {
        return Err(format!(
            "{}: [package] must define non-empty `name` and `version` strings",
            path.display()
        ));
    };
    let mut dependencies = std::collections::HashMap::new();
    for (name, raw) in raw_dependencies {
        let Some(dependency_path) = raw.path else {
            return Err(format!(
                "{}:{}: dependency `{name}` must define a `path`",
                path.display(),
                raw.line
            ));
        };
        dependencies.insert(
            name,
            Dependency {
                path: dependency_path,
                constraint: raw.constraint,
                line: raw.line,
            },
        );
    }
    Ok(PackageManifest {
        root,
        version,
        dependencies,
    })
}

fn parse_inline_dependency(
    name: &str,
    value: &str,
    manifest_path: &Path,
    line_number: usize,
    root: &Path,
) -> Result<RawDependency, String> {
    let fields = parse_inline_table(value).map_err(|message| {
        format!(
            "{}:{}: {message}",
            manifest_path.display(),
            line_number
        )
    })?;
    let mut dependency_path: Option<String> = None;
    let mut constraint: Option<VersionConstraint> = None;
    for (key, field_value) in fields {
        match key.as_str() {
            "path" => {
                if dependency_path.is_some() {
                    return Err(format!(
                        "{}:{}: duplicate path for dependency `{name}`",
                        manifest_path.display(),
                        line_number
                    ));
                }
                dependency_path = Some(field_value);
            }
            "version" => {
                if constraint.is_some() {
                    return Err(format!(
                        "{}:{}: duplicate version for dependency `{name}`",
                        manifest_path.display(),
                        line_number
                    ));
                }
                constraint = Some(parse_dependency_constraint(
                    &field_value,
                    manifest_path,
                    line_number,
                )?);
            }
            other => {
                return Err(format!(
                    "{}:{}: unsupported dependency key `{other}`",
                    manifest_path.display(),
                    line_number
                ));
            }
        }
    }
    let Some(dependency_path) = dependency_path else {
        return Err(format!(
            "{}:{}: dependency `{name}` must define a `path`",
            manifest_path.display(),
            line_number
        ));
    };
    if dependency_path.is_empty() {
        return Err(format!(
            "{}:{}: dependency path cannot be empty",
            manifest_path.display(),
            line_number
        ));
    }
    Ok(RawDependency {
        path: Some(root.join(dependency_path)),
        constraint,
        line: line_number,
    })
}

fn parse_dependency_constraint(
    text: &str,
    manifest_path: &Path,
    line_number: usize,
) -> Result<VersionConstraint, String> {
    VersionConstraint::parse(text).map_err(|message| {
        format!(
            "{}:{}: {message}",
            manifest_path.display(),
            line_number
        )
    })
}

fn parse_inline_table(value: &str) -> Result<Vec<(String, String)>, String> {
    let Some(inner) = value
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return Err("expected an inline table like `{ path = \"...\" }`".to_owned());
    };
    let mut fields = Vec::new();
    let mut rest = inner.trim();
    while !rest.is_empty() {
        let Some((raw_key, after_key)) = rest.split_once('=') else {
            return Err("expected `key = \"value\"` in inline table".to_owned());
        };
        let key = raw_key.trim();
        if !is_identifier(key) {
            return Err(format!("inline table key `{key}` must be an identifier"));
        }
        let after_key = after_key.trim_start();
        let Some(after_quote) = after_key.strip_prefix('"') else {
            return Err(format!(
                "inline table key `{key}` requires a quoted string value"
            ));
        };
        let Some(end_quote) = after_quote.find('"') else {
            return Err(format!("unterminated string for inline table key `{key}`"));
        };
        fields.push((key.to_owned(), after_quote[..end_quote].to_owned()));
        let remaining = after_quote[end_quote + 1..].trim_start();
        if remaining.is_empty() {
            rest = "";
        } else if let Some(after_comma) = remaining.strip_prefix(',') {
            rest = after_comma.trim_start();
        } else {
            return Err("expected `,` between inline table entries".to_owned());
        }
    }
    Ok(fields)
}

fn quoted_string(value: &str) -> Option<&str> {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
}

#[derive(Debug)]
struct ResolvedDependency {
    key: String,
    path: PathBuf,
    version: SemVer,
    hash: u64,
}

fn resolve_dependency_graph(
    manifest: &PackageManifest,
) -> Result<Vec<ResolvedDependency>, String> {
    let root_manifest = manifest.root.join("axle.toml");
    let root_canonical = fs::canonicalize(&root_manifest).unwrap_or(root_manifest);
    let mut seen = std::collections::HashMap::new();
    seen.insert(root_canonical, String::new());
    let mut resolved = Vec::new();
    resolve_manifest_dependencies(manifest, "", &mut seen, &mut resolved)?;
    resolved.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(resolved)
}

fn resolve_manifest_dependencies(
    manifest: &PackageManifest,
    prefix: &str,
    seen: &mut std::collections::HashMap<PathBuf, String>,
    resolved: &mut Vec<ResolvedDependency>,
) -> Result<(), String> {
    let manifest_path = manifest.root.join("axle.toml");
    let mut names: Vec<_> = manifest.dependencies.keys().cloned().collect();
    names.sort();
    for name in names {
        let dependency = &manifest.dependencies[&name];
        let dependency_manifest = load_dependency_manifest(&name, dependency, &manifest_path)?;
        let dependency_manifest_path = dependency_manifest.root.join("axle.toml");
        let canonical_manifest = fs::canonicalize(&dependency_manifest_path)
            .unwrap_or(dependency_manifest_path);
        let direct = prefix.is_empty();
        let already_seen = seen.contains_key(&canonical_manifest);
        if already_seen && !direct {
            continue;
        }
        let key = if direct {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let canonical_root = canonical_manifest
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| dependency_manifest.root.clone());
        if !already_seen {
            seen.insert(canonical_manifest.clone(), key.clone());
        }
        resolved.push(ResolvedDependency {
            key: key.clone(),
            path: canonical_root,
            version: dependency_manifest.version,
            hash: simple_hash(&canonical_manifest),
        });
        if !already_seen {
            resolve_manifest_dependencies(&dependency_manifest, &key, seen, resolved)?;
        }
    }
    Ok(())
}

fn load_dependency_manifest(
    name: &str,
    dependency: &Dependency,
    manifest_path: &Path,
) -> Result<PackageManifest, String> {
    let dependency_manifest_path = dependency.path.join("axle.toml");
    let contents = fs::read_to_string(&dependency_manifest_path).map_err(|error| {
        format!(
            "{}:{}: dependency `{name}` could not read '{}': {error}",
            manifest_path.display(),
            dependency.line,
            dependency_manifest_path.display()
        )
    })?;
    let dependency_manifest = parse_package_manifest(&dependency_manifest_path, &contents)?;
    if let Some(constraint) = &dependency.constraint {
        if !constraint.matches(dependency_manifest.version) {
            return Err(format!(
                "{}:{}: dependency `{name}` requires version `{constraint}` but '{}' provides {}",
                manifest_path.display(),
                dependency.line,
                dependency_manifest_path.display(),
                dependency_manifest.version
            ));
        }
    }
    Ok(dependency_manifest)
}

fn collect_source_files(
    path: &Path,
    module_name: String,
    visited: &mut std::collections::HashMap<PathBuf, String>,
    files: &mut Vec<SourceFile>,
) -> Result<String, String> {
    let canonical = fs::canonicalize(path)
        .map_err(|error| format!("could not read '{}': {error}", path.display()))?;
    if let Some(previous_module) = visited.get(&canonical) {
        return Ok(previous_module.clone());
    }
    visited.insert(canonical.clone(), module_name.clone());

    let text = fs::read_to_string(&canonical)
        .map_err(|error| format!("could not read '{}': {error}", canonical.display()))?;
    let program = axle_parser::parse(&text).map_err(|error| {
        format!(
            "{}:{}:{}: {error}",
            canonical.display(),
            error.line,
            error.column
        )
    })?;
    let base = canonical.parent().unwrap_or_else(|| Path::new("."));
    let manifest = package_manifest_for(&canonical)?;
    let mut module_imports = std::collections::HashMap::new();

    for import in &program.imports {
        let literal = &text[import.path.offset..import.path.offset + import.path.length];
        let relative = if import.is_module {
            format!("{literal}.axl")
        } else {
            literal
                .strip_prefix('"')
                .and_then(|literal| literal.strip_suffix('"'))
                .ok_or_else(|| {
                    format!(
                        "{}:{}:{}: invalid import path",
                        canonical.display(),
                        error_line(&text, import.path.offset),
                        error_column(&text, import.path.offset)
                    )
                })?
                .to_owned()
        };
        if relative.is_empty() {
            return Err(format!(
                "{}:{}:{}: import path cannot be empty",
                canonical.display(),
                error_line(&text, import.path.offset),
                error_column(&text, import.path.offset)
            ));
        }
        let alias = import.alias.map_or_else(
            || module_alias(&relative),
            |span| text[span.offset..span.offset + span.length].to_owned(),
        );
        if !is_identifier(&alias) {
            return Err(format!(
                "{}:{}:{}: invalid module alias `{alias}`",
                canonical.display(),
                error_line(&text, import.span.offset),
                error_column(&text, import.span.offset)
            ));
        }
        if module_imports.contains_key(&alias) {
            return Err(format!(
                "{}:{}:{}: duplicate module alias `{alias}`",
                canonical.display(),
                error_line(&text, import.span.offset),
                error_column(&text, import.span.offset)
            ));
        }
        let child_module = if module_name.is_empty() {
            alias.clone()
        } else {
            format!("{module_name}::{alias}")
        };
        let dependency = manifest
            .as_ref()
            .and_then(|manifest| manifest.dependencies.get(&relative));
        let import_path = if import.is_module {
            resolve_module_path(base, &relative)?
        } else if let Some(dependency) = dependency {
            let library = dependency.path.join("src/lib.axl");
            if !library.is_file() {
                return Err(format!(
                    "dependency `{relative}` must contain '{}'",
                    library.display()
                ));
            }
            library
        } else {
            base.join(&relative)
        };
        let actual_module = collect_source_files(&import_path, child_module, visited, files)?;
        module_imports.insert(alias, actual_module);
    }

    files.push(SourceFile {
        path: canonical.clone(),
        text,
        imports: program.imports.iter().map(|import| import.span).collect(),
        module: axle_types::ModuleInfo {
            name: module_name.clone(),
            start: 0,
            end: 0,
            imports: module_imports,
        },
    });
    Ok(module_name)
}

fn resolve_module_path(base: &Path, relative: &str) -> Result<PathBuf, String> {
    let flat = base.join(relative);
    if flat.is_file() {
        return Ok(flat);
    }
    let nested = base.join(module_alias(relative)).join("mod.axl");
    if nested.is_file() {
        return Ok(nested);
    }
    Err(format!(
        "module `{}` was not found (looked for '{}' and '{}')",
        relative.trim_end_matches(".axl"),
        flat.display(),
        nested.display()
    ))
}

fn module_alias(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(path)
        .to_owned()
}

fn is_identifier(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && characters.all(|character| character == '_' || character.is_ascii_alphanumeric())
}

fn error_line(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1
}

fn error_column(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    let prefix = &text[..offset];
    let line_start = prefix.rfind('\n').map_or(0, |index| index + 1);
    text[line_start..offset].chars().count() + 1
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
    let unit = build_source_unit(path)?;
    let qbe_modules = compile_source_unit_to_qbe(&unit)
        .map_err(|error| format!("{}: {error}", path.display()))?;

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
        &qbe_modules,
        qbe_bin,
        cc,
        expected_stdout.as_deref().unwrap_or(&[]),
        expected_exit,
    );
    let _ = fs::remove_dir_all(&directory);
    result.map(|()| true)
}

fn compile_source_unit_to_qbe(unit: &SourceUnit) -> Result<Vec<String>, String> {
    let program = axle_parser::parse(&unit.code)
        .map_err(|error| format!("{}:{}: parse error: {error}", error.line, error.column))?;
    let type_info =
        axle_types::check_with_modules(&program, &unit.code, &unit.modules).map_err(|errors| {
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
    let optimized = axle_opt::optimize(&cfg, &unit.code)
        .map_err(|error| {
            format!(
                "optimization failed at byte {}: {}",
                error.span.offset, error.message
            )
        })?
        .program;
    axle_codegen::emit_qbe_modules(&optimized, &unit.code, &unit.modules).map_err(|error| {
        format!(
            "QBE codegen failed at byte {}: {}",
            error.span.offset, error.message
        )
    })
}

#[cfg(test)]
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
    qbe_modules: &[String],
    qbe_bin: &str,
    cc: &str,
    expected_stdout: &[u8],
    expected_exit: i32,
) -> Result<(), String> {
    let runtime = directory.join("axle_runtime.c");
    let runtime_header = directory.join("axle_runtime.h");
    let http = directory.join("axle_http.c");
    let http_header = directory.join("axle_http.h");
    let stdlib = directory.join("axle_stdlib.c");
    let stdlib_header = directory.join("axle_stdlib.h");
    let executable = directory.join("program");

    fs::write(&runtime, AXLE_RUNTIME_C)
        .map_err(|error| format!("could not write '{}': {error}", runtime.display()))?;
    fs::write(&runtime_header, AXLE_RUNTIME_H)
        .map_err(|error| format!("could not write '{}': {error}", runtime_header.display()))?;
    fs::write(&http, AXLE_HTTP_C)
        .map_err(|error| format!("could not write '{}': {error}", http.display()))?;
    fs::write(&http_header, AXLE_HTTP_H)
        .map_err(|error| format!("could not write '{}': {error}", http_header.display()))?;
    fs::write(&stdlib, AXLE_STDLIB_C)
        .map_err(|error| format!("could not write '{}': {error}", stdlib.display()))?;
    fs::write(&stdlib_header, AXLE_STDLIB_H)
        .map_err(|error| format!("could not write '{}': {error}", stdlib_header.display()))?;

    let mut compiler_arguments = Vec::new();
    let cache_root = if env::var_os("AXLE_NO_CACHE").is_some() {
        None
    } else {
        Some(env::temp_dir().join("axle-cache"))
    };
    for (index, module) in qbe_modules.iter().enumerate() {
        if !module.contains("function ") && !module.contains("data ") {
            continue;
        }
        let cache_key = module_cache_key(module, qbe_bin);
        let asm = compile_module_assembly(
            cache_root.as_deref(),
            cache_key,
            module,
            qbe_bin,
            directory,
            index,
        )?;
        compiler_arguments.push(asm.display().to_string());
    }
    if compiler_arguments.is_empty() {
        return Err("no source module emitted native code".to_owned());
    }
    compiler_arguments.extend([
        runtime.display().to_string(),
        http.display().to_string(),
        stdlib.display().to_string(),
        "-o".to_owned(),
        executable.display().to_string(),
    ]);
    run_tool(cc, &compiler_arguments)?;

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
    fn parses_positive_fuzz_and_benchmark_counts() {
        assert_eq!(parse_positive_count("10", "iterations"), Ok(10));
        let zero = parse_positive_count("0", "iterations")
            .expect_err("zero count should be rejected");
        assert!(zero.contains("positive integer"), "{zero}");
        let invalid = parse_positive_count("many", "passes")
            .expect_err("non-numeric count should be rejected");
        assert!(invalid.contains("passes must be a positive integer"), "{invalid}");
    }

    #[test]
    fn generates_deterministic_fuzz_mutations() {
        let source = "fn main() -> int { return 0; }";
        for iteration in 0..8 {
            let first = fuzz_mutation(source, iteration);
            let second = fuzz_mutation(source, iteration);
            assert_eq!(first, second);
            assert_ne!(first, source);
        }
        assert!(!fuzz_mutation("", 0).is_empty());
    }

    #[test]
    fn classifies_fuzz_pipeline_outcomes() {
        assert_eq!(
            fuzz_outcome("fn main() -> int { return 0; }"),
            FuzzOutcome::Validated
        );
        assert_eq!(fuzz_outcome("fn main( -> {"), FuzzOutcome::Rejected);
        assert_eq!(
            fuzz_outcome("fn main() -> int { let x = \"text\"; return x; }"),
            FuzzOutcome::Parsed
        );
    }

    #[test]
    fn formats_benchmark_timings() {
        let durations = [
            std::time::Duration::from_millis(2),
            std::time::Duration::from_millis(4),
        ];
        let output = format_benchmark("program.axl", 2, &durations);
        assert!(output.contains("2 check passes of program.axl"), "{output}");
        assert!(output.contains("in 6.000 ms"), "{output}");
        assert!(output.contains("avg 3.000 ms"), "{output}");
        assert!(output.contains("min 2.000 ms"), "{output}");
        assert!(output.contains("max 4.000 ms"), "{output}");
    }

    #[test]
    fn formats_blocks_and_statements() {
        let formatted = format_axle_source("fn main() -> int { return 0; }");
        assert!(formatted.contains("fn main() -> int"));
        assert!(formatted.contains("    return 0;\n"));
        assert!(formatted.contains("}\n"));
    }

    #[cfg(unix)]
    #[test]
    fn caches_module_assembly_and_reuses_it() {
        use std::os::unix::fs::PermissionsExt;

        let directory =
            temp_directory(Path::new("assembly-cache")).expect("test directory should be created");
        let cache_root = directory.join("cache");
        let count_file = directory.join("invocations");
        let script = directory.join("fake-qbe.sh");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\n\
                 echo run >> \"{}\"\n\
                 out=\"\"\n\
                 prev=\"\"\n\
                 for arg in \"$@\"; do\n\
                 \x20 if [ \"$prev\" = \"-o\" ]; then out=\"$arg\"; fi\n\
                 \x20 prev=\"$arg\"\n\
                 done\n\
                 printf 'fake assembly\\n' > \"$out\"\n",
                count_file.display()
            ),
        )
        .expect("fake QBE script should be written");
        let mut permissions = fs::metadata(&script)
            .expect("fake QBE metadata should exist")
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("fake QBE should be executable");

        let qbe = script.display().to_string();
        let key = module_cache_key("module il", &qbe);
        assert_eq!(key, module_cache_key("module il", &qbe));
        assert_ne!(key, module_cache_key("different il", &qbe));
        let work = directory.join("work");
        fs::create_dir_all(&work).expect("work directory should be created");

        let first =
            compile_module_assembly(Some(&cache_root), key, "module il", &qbe, &work, 0)
                .expect("first module compile should succeed");
        let second =
            compile_module_assembly(Some(&cache_root), key, "module il", &qbe, &work, 0)
                .expect("second module compile should succeed");
        let cached = cache_root.join(format!("{key:016x}.s"));
        assert_eq!(second, cached);
        assert_eq!(
            fs::read_to_string(&first).expect("first assembly should be readable"),
            "fake assembly\n"
        );
        assert_eq!(
            fs::read_to_string(&cached).expect("cached assembly should be readable"),
            "fake assembly\n"
        );
        assert_eq!(
            fs::read_to_string(&count_file)
                .expect("invocation log should be readable")
                .lines()
                .count(),
            1
        );

        compile_module_assembly(None, key, "module il", &qbe, &work, 1)
            .expect("uncached module compile should succeed");
        assert_eq!(
            fs::read_to_string(&count_file)
                .expect("invocation log should be readable")
                .lines()
                .count(),
            2
        );

        fs::remove_dir_all(&directory).expect("temporary cache test directory should be removed");
    }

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
        assert!(AXLE_RUNTIME_C.contains("axle_arena_reset"));
        assert!(AXLE_RUNTIME_H.contains("axle_arena_enter"));
        assert!(AXLE_RUNTIME_H.contains("axle_realloc"));
    }

    #[test]
    fn renders_tokens_with_one_based_positions() {
        let source = "fn main() -> int { return 42; }";
        let tokens = axle_lexer::lex(source);
        let expected = [
            "1:1\tFn\tfn",
            "1:4\tIdentifier\tmain",
            "1:8\tLeftParen\t(",
            "1:9\tRightParen\t)",
            "1:11\tArrow\t->",
            "1:14\tInt\tint",
            "1:18\tLeftBrace\t{",
            "1:20\tReturn\treturn",
            "1:27\tIntLiteral\t42",
            "1:29\tSemicolon\t;",
            "1:31\tRightBrace\t}",
            "1:32\tEof\t",
        ]
        .join("\n")
            + "\n";

        assert_eq!(render_tokens(source, &tokens), expected);
    }

    #[test]
    fn flags_unknown_characters_and_unterminated_strings() {
        let tokens = axle_lexer::lex("let x = @; let s = \"oops;");
        assert!(tokens.iter().any(|token| is_lexical_error(token.kind)));
        assert!(is_lexical_error(axle_lexer::TokenKind::UnterminatedString));
        assert!(!is_lexical_error(axle_lexer::TokenKind::Identifier));
    }

    #[test]
    fn compiles_a_program_through_every_stage_before_running_it() {
        let qbe = compile_to_qbe("fn main() -> int { return 1 + 2; }")
            .expect("the full pipeline should succeed");
        assert!(qbe.contains("copy 3"));
        assert!(!qbe.contains(" =l add "));
    }

    #[test]
    fn resolves_a_manifest_local_library_as_a_module() {
        let directory =
            temp_directory(Path::new("local-library")).expect("test directory should be created");
        let app = directory.join("app");
        let library = directory.join("library");
        fs::create_dir_all(app.join("src")).expect("app source directory should be created");
        fs::create_dir_all(library.join("src"))
            .expect("library source directory should be created");
        fs::write(
            app.join("axle.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\
             [dependencies]\nutil = \"../library\"\n",
        )
        .expect("app manifest should be written");
        fs::write(
            app.join("src/main.axl"),
            "mod core;\n\
             import \"util\" as util;\n\
             fn init() -> int { print(\"app init\"); return 0; }\n\
             fn main() -> int { return util::answer() + core::value(); }\n",
        )
        .expect("app source should be written");
        fs::write(
            app.join("src/core.axl"),
            "pub fn value() -> int { return 1; }\n",
        )
        .expect("local module source should be written");
        fs::write(
            library.join("axle.toml"),
            "[package]\nname = \"library\"\nversion = \"0.1.0\"\n",
        )
        .expect("library manifest should be written");
        fs::write(
            library.join("src/lib.axl"),
            "pub fn init() -> int { print(\"library init\"); return 0; }\n\
             pub fn answer() -> int { return 42; }\n",
        )
        .expect("library source should be written");

        let result = (|| {
            let unit = build_source_unit(&app)?;
            let program = axle_parser::parse(&unit.code).map_err(|error| error.to_string())?;
            let type_info = axle_types::check_with_modules(&program, &unit.code, &unit.modules)
                .map_err(|errors| {
                    errors
                        .into_iter()
                        .map(|error| error.message)
                        .collect::<Vec<_>>()
                        .join("\n")
                })?;
            let ir = axle_ir::lower(&program, &type_info).map_err(|error| error.to_string())?;
            let cfg = axle_cfg::lower(&ir).map_err(|error| error.to_string())?;
            let optimized =
                axle_opt::optimize(&cfg, &unit.code).map_err(|error| error.to_string())?;
            let qbe_modules =
                axle_codegen::emit_qbe_modules(&optimized.program, &unit.code, &unit.modules)
                    .map_err(|error| error.to_string())?;
            if qbe_modules.len() != 3 {
                return Err("each source file should produce its own QBE unit".to_owned());
            }
            if !qbe_modules[0].contains("export function")
                || !qbe_modules[1].contains("export function")
            {
                return Err("module functions should be externally linkable".to_owned());
            }
            let qbe = qbe_modules.last().ok_or("root module should be emitted")?;
            let entry = qbe
                .find("export function w $main")
                .ok_or("native entry point should be emitted")?;
            let entry = &qbe[entry..];
            let library_init = entry
                .find("call $axle_fn1()")
                .ok_or("library initializer should run first")?;
            let app_init = entry
                .find("call $axle_fn3()")
                .ok_or("package initializer should run after its dependency")?;
            let main = entry
                .find("call $axle_fn4()")
                .ok_or("main should run after module initialization")?;
            if !(library_init < app_init && app_init < main) {
                return Err("module initialization order is not dependency-first".to_owned());
            }
            Ok::<_, String>(())
        })();

        fs::remove_dir_all(&directory).expect("temporary package should be removed");
        result.expect("local dependency should compile through all compiler stages");
    }

    #[test]
    fn parses_inline_and_table_dependency_constraints() {
        let manifest = parse_package_manifest(
            Path::new("/tmp/app/axle.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\
             [dependencies]\ntext = { path = \"../axle-text\", version = \"^0.1.0\" }\n",
        )
        .expect("inline dependency table should parse");
        let text = &manifest.dependencies["text"];
        assert_eq!(text.path, PathBuf::from("/tmp/app/../axle-text"));
        assert_eq!(
            text.constraint
                .as_ref()
                .expect("constraint should be recorded")
                .to_string(),
            "^0.1.0"
        );

        let manifest = parse_package_manifest(
            Path::new("/tmp/app/axle.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\
             [dependencies.geometry]\npath = \"../geometry\"\nversion = \"~1.2.0\"\n",
        )
        .expect("dependency table should parse");
        let geometry = &manifest.dependencies["geometry"];
        assert_eq!(geometry.path, PathBuf::from("/tmp/app/../geometry"));
        assert_eq!(
            geometry
                .constraint
                .as_ref()
                .expect("constraint should be recorded")
                .to_string(),
            "~1.2.0"
        );

        let error = parse_package_manifest(
            Path::new("/tmp/app/axle.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\
             [dependencies]\ntext = { version = \"^0.1.0\" }\n",
        )
        .err()
        .expect("pathless dependency should be rejected");
        assert!(error.contains("must define a `path`"), "{error}");
    }

    #[test]
    fn validates_dependency_versions_during_resolution_and_locking() {
        let directory = temp_directory(Path::new("version-constraints"))
            .expect("test directory should be created");
        let app = directory.join("app");
        let library = directory.join("library");
        fs::create_dir_all(app.join("src")).expect("app source directory should be created");
        fs::create_dir_all(library.join("src"))
            .expect("library source directory should be created");
        fs::write(
            app.join("axle.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\
             [dependencies]\nutil = { path = \"../library\", version = \"^1.2.0\" }\n",
        )
        .expect("app manifest should be written");
        fs::write(
            app.join("src/main.axl"),
            "import \"util\" as util;\nfn main() -> int { return util::answer(); }\n",
        )
        .expect("app source should be written");
        fs::write(
            library.join("axle.toml"),
            "[package]\nname = \"library\"\nversion = \"1.2.3\"\n",
        )
        .expect("library manifest should be written");
        fs::write(
            library.join("src/lib.axl"),
            "pub fn answer() -> int { return 42; }\n",
        )
        .expect("library source should be written");

        build_source_unit(&app).expect("matching dependency version should resolve");
        let lock_path = write_lockfile(&app).expect("matching dependency version should lock");
        let lock = fs::read_to_string(&lock_path).expect("lockfile should be readable");
        assert!(
            lock.contains("util = { path = \"")
                && lock.contains("version = \"1.2.3\"")
                && lock.contains("hash = \""),
            "{lock}"
        );

        fs::write(
            library.join("axle.toml"),
            "[package]\nname = \"library\"\nversion = \"2.0.0\"\n",
        )
        .expect("library manifest should be updated");
        let resolution_error = build_source_unit(&app)
            .err()
            .expect("mismatched dependency version should fail resolution");
        assert!(
            resolution_error.contains("dependency `util` requires version `^1.2.0`")
                && resolution_error.contains("provides 2.0.0"),
            "{resolution_error}"
        );
        let lock_error = write_lockfile(&app)
            .expect_err("mismatched dependency version should fail locking");
        assert!(
            lock_error.contains("dependency `util` requires version `^1.2.0`")
                && lock_error.contains("provides 2.0.0"),
            "{lock_error}"
        );

        fs::remove_dir_all(&directory).expect("temporary package should be removed");
    }

    #[test]
    fn validates_and_locks_transitive_dependencies() {
        let directory = temp_directory(Path::new("transitive-dependencies"))
            .expect("test directory should be created");
        let app = directory.join("app");
        let util = directory.join("util");
        let math = directory.join("math");
        for package in [&app, &util, &math] {
            fs::create_dir_all(package.join("src"))
                .expect("package source directory should be created");
        }
        fs::write(
            app.join("axle.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\
             [dependencies]\nutil = { path = \"../util\", version = \"^1.0.0\" }\n",
        )
        .expect("app manifest should be written");
        fs::write(
            app.join("src/main.axl"),
            "import \"util\" as util;\nfn main() -> int { return util::answer(); }\n",
        )
        .expect("app source should be written");
        fs::write(
            util.join("axle.toml"),
            "[package]\nname = \"util\"\nversion = \"1.2.3\"\n\
             [dependencies]\nmath = { path = \"../math\", version = \"^2.0.0\" }\n",
        )
        .expect("util manifest should be written");
        fs::write(
            util.join("src/lib.axl"),
            "import \"math\" as math;\n\
             pub fn answer() -> int { return math::base() + 1; }\n",
        )
        .expect("util source should be written");
        fs::write(
            math.join("axle.toml"),
            "[package]\nname = \"math\"\nversion = \"2.1.0\"\n",
        )
        .expect("math manifest should be written");
        fs::write(
            math.join("src/lib.axl"),
            "pub fn base() -> int { return 41; }\n",
        )
        .expect("math source should be written");

        build_source_unit(&app).expect("transitive dependency graph should resolve");
        let lock_path = write_lockfile(&app).expect("transitive dependencies should lock");
        let lock = fs::read_to_string(&lock_path).expect("lockfile should be readable");
        let util_root = fs::canonicalize(&util).expect("util path should canonicalize");
        let math_root = fs::canonicalize(&math).expect("math path should canonicalize");
        let util_line = format!(
            "util = {{ path = \"{}\", version = \"1.2.3\", hash = \"",
            util_root.display()
        );
        let math_line = format!(
            "\"util/math\" = {{ path = \"{}\", version = \"2.1.0\", hash = \"",
            math_root.display()
        );
        let util_offset = lock.find(&util_line).expect("direct dependency should lock");
        let math_offset = lock
            .find(&math_line)
            .expect("transitive dependency should lock");
        assert!(util_offset < math_offset, "{lock}");

        fs::write(
            math.join("axle.toml"),
            "[package]\nname = \"math\"\nversion = \"3.0.0\"\n",
        )
        .expect("math manifest should be updated");
        let resolution_error = build_source_unit(&app)
            .err()
            .expect("mismatched transitive version should fail resolution");
        assert!(
            resolution_error.contains("dependency `math` requires version `^2.0.0`")
                && resolution_error.contains("provides 3.0.0"),
            "{resolution_error}"
        );
        let lock_error = write_lockfile(&app)
            .expect_err("mismatched transitive version should fail locking");
        assert!(
            lock_error.contains("dependency `math` requires version `^2.0.0`")
                && lock_error.contains("provides 3.0.0"),
            "{lock_error}"
        );

        fs::remove_dir_all(&directory).expect("temporary package should be removed");
    }

    #[test]
    fn validates_diamond_dependencies_and_terminates_on_cycles() {
        let directory = temp_directory(Path::new("diamond-dependencies"))
            .expect("test directory should be created");
        let app = directory.join("app");
        let alpha = directory.join("alpha");
        let beta = directory.join("beta");
        let shared = directory.join("shared");
        for package in [&app, &alpha, &beta, &shared] {
            fs::create_dir_all(package.join("src"))
                .expect("package source directory should be created");
        }
        fs::write(
            app.join("axle.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\
             [dependencies]\nalpha = { path = \"../alpha\", version = \"^1.0.0\" }\n\
             alpha_alias = { path = \"../alpha\", version = \"^1.0.0\" }\n\
             beta = { path = \"../beta\", version = \"^1.0.0\" }\n",
        )
        .expect("app manifest should be written");
        fs::write(
            alpha.join("axle.toml"),
            "[package]\nname = \"alpha\"\nversion = \"1.0.0\"\n\
             [dependencies]\nshared = { path = \"../shared\", version = \"^1.0.0\" }\n",
        )
        .expect("alpha manifest should be written");
        fs::write(
            beta.join("axle.toml"),
            "[package]\nname = \"beta\"\nversion = \"1.0.0\"\n\
             [dependencies]\nshared = { path = \"../shared\", version = \"^1.0.0\" }\n",
        )
        .expect("beta manifest should be written");
        fs::write(
            shared.join("axle.toml"),
            "[package]\nname = \"shared\"\nversion = \"1.1.0\"\n\
             [dependencies]\nalpha = { path = \"../alpha\", version = \"^1.0.0\" }\n",
        )
        .expect("shared manifest should be written");

        let manifest = parse_package_manifest(
            &app.join("axle.toml"),
            &fs::read_to_string(app.join("axle.toml")).expect("app manifest should be readable"),
        )
        .expect("app manifest should parse");
        let resolved = resolve_dependency_graph(&manifest)
            .expect("diamond graph with a cycle should resolve");
        let keys: Vec<_> = resolved
            .iter()
            .map(|dependency| dependency.key.as_str())
            .collect();
        assert_eq!(keys, vec!["alpha", "alpha/shared", "alpha_alias", "beta"]);
        let shared_versions: Vec<_> = resolved
            .iter()
            .filter(|dependency| dependency.key.ends_with("/shared"))
            .map(|dependency| dependency.version)
            .collect();
        assert_eq!(shared_versions, vec![SemVer::new(1, 1, 0)]);

        fs::write(
            beta.join("axle.toml"),
            "[package]\nname = \"beta\"\nversion = \"1.0.0\"\n\
             [dependencies]\nshared = { path = \"../shared\", version = \"^2.0.0\" }\n",
        )
        .expect("beta manifest should be updated");
        let manifest = parse_package_manifest(
            &app.join("axle.toml"),
            &fs::read_to_string(app.join("axle.toml")).expect("app manifest should be readable"),
        )
        .expect("app manifest should parse");
        let error = resolve_dependency_graph(&manifest)
            .expect_err("conflicting constraints on a shared dependency should fail");
        assert!(
            error.contains("dependency `shared` requires version `^2.0.0`")
                && error.contains("provides 1.1.0"),
            "{error}"
        );

        fs::remove_dir_all(&directory).expect("temporary package should be removed");
    }
}
