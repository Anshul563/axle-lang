use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    match args.as_slice() {
        [_, flag] if flag == "--version" => {
            println!("Axle compiler 0.1.0");
            ExitCode::SUCCESS
        }
        [_, command, path] if command == "parse" => parse_file(path),
        [_, command, path] if command == "check" => check_file(path),
        [_, command, path] if command == "ir" => ir_file(path),
        [_, command, path] if command == "cfg" => cfg_file(path),
        [_, command, path] if command == "qbe" => qbe_file(path),
        [_, command, path] if command == "build" => build_file(path, None),
        [_, command, path, flag, output] if command == "build" && flag == "-o" => {
            build_file(path, Some(output))
        }
        _ => {
            eprintln!(
                "Usage: axle [--version] | axle parse <file.axl> | axle check <file.axl> | axle ir <file.axl> | axle cfg <file.axl> | axle qbe <file.axl> | axle build <file.axl> [-o <binary>]"
            );
            ExitCode::from(2)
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

fn check_file(path: &str) -> ExitCode {
    let (source, program) = match load_program(path) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };

    if check_program(&program, &source, path).is_ok() {
        println!("Type check passed for {path}");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn ir_file(path: &str) -> ExitCode {
    let (source, program) = match load_program(path) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    let type_info = match check_program(&program, &source, path) {
        Ok(type_info) => type_info,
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
    let (source, program) = match load_program(path) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    let type_info = match check_program(&program, &source, path) {
        Ok(type_info) => type_info,
        Err(status) => return status,
    };
    let ir = match axle_ir::lower(&program, &type_info) {
        Ok(ir) => ir,
        Err(error) => {
            eprintln!(
                "axle: IR lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };

    match axle_cfg::lower(&ir) {
        Ok(cfg) => {
            println!("{cfg:#?}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "axle: CFG lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            ExitCode::FAILURE
        }
    }
}

fn qbe_file(path: &str) -> ExitCode {
    let (source, program) = match load_program(path) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    let type_info = match check_program(&program, &source, path) {
        Ok(type_info) => type_info,
        Err(status) => return status,
    };
    let ir = match axle_ir::lower(&program, &type_info) {
        Ok(ir) => ir,
        Err(error) => {
            eprintln!(
                "axle: IR lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };
    let cfg = match axle_cfg::lower(&ir) {
        Ok(cfg) => cfg,
        Err(error) => {
            eprintln!(
                "axle: CFG lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };

    match axle_codegen::emit_qbe(&cfg, &source) {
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
    let (source, program) = match load_program(path) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    let type_info = match check_program(&program, &source, path) {
        Ok(type_info) => type_info,
        Err(status) => return status,
    };
    let ir = match axle_ir::lower(&program, &type_info) {
        Ok(ir) => ir,
        Err(error) => {
            eprintln!(
                "axle: IR lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };
    let cfg = match axle_cfg::lower(&ir) {
        Ok(cfg) => cfg,
        Err(error) => {
            eprintln!(
                "axle: CFG lowering failed at byte {}: {}",
                error.span.offset, error.message
            );
            return ExitCode::FAILURE;
        }
    };
    let qbe_il = match axle_codegen::emit_qbe(&cfg, &source) {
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

const AXLE_RUNTIME_C: &str = include_str!("../../../runtime/axle_runtime.c");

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
    let compiler = env::var("CC").unwrap_or_else(|_| "cc".to_owned());
    let unique = format!("axle-build-{}", std::process::id());
    let temp_directory = env::temp_dir().join(unique);
    fs::create_dir_all(&temp_directory)
        .map_err(|error| format!("could not create temporary build directory: {error}"))?;
    let il_path = temp_directory.join("program.ssa");
    let assembly_path = temp_directory.join("program.s");
    let runtime_path = temp_directory.join("axle_runtime.c");

    let result = (|| {
        fs::write(&il_path, qbe_il)
            .map_err(|error| format!("could not write temporary QBE IL: {error}"))?;
        fs::write(&runtime_path, AXLE_RUNTIME_C)
            .map_err(|error| format!("could not write temporary runtime source: {error}"))?;

        let qbe_status = Command::new(&qbe)
            .args(["-t", "amd64_sysv", "-o"])
            .arg(&assembly_path)
            .arg(&il_path)
            .status()
            .map_err(|error| {
                format!("could not run QBE (`{qbe}`); install QBE or set AXLE_QBE: {error}")
            })?;
        if !qbe_status.success() {
            return Err(format!("QBE exited with status {qbe_status}"));
        }

        let compiler_status = Command::new(&compiler)
            .arg(&assembly_path)
            .arg(&runtime_path)
            .arg("-o")
            .arg(output_path)
            .status()
            .map_err(|error| {
                format!(
                    "could not run C compiler (`{compiler}`); install a C compiler or set CC: {error}"
                )
            })?;
        if !compiler_status.success() {
            return Err(format!("C compiler exited with status {compiler_status}"));
        }
        Ok(())
    })();

    let _ = fs::remove_file(&il_path);
    let _ = fs::remove_file(&assembly_path);
    let _ = fs::remove_file(&runtime_path);
    let _ = fs::remove_dir(&temp_directory);
    result
}

fn check_program(
    program: &axle_parser::Program,
    source: &str,
    path: &str,
) -> Result<axle_types::TypeInfo, ExitCode> {
    match axle_types::check(program, source) {
        Ok(type_info) => Ok(type_info),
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
}
