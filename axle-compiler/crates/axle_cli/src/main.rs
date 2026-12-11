use std::env;
use std::fs;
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
        _ => {
            eprintln!(
                "Usage: axle [--version] | axle parse <file.axl> | axle check <file.axl> | axle ir <file.axl> | axle cfg <file.axl> | axle qbe <file.axl>"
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
