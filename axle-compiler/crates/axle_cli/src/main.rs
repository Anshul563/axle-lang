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
        _ => {
            eprintln!("Usage: axle [--version] | axle parse <file.axl>");
            ExitCode::from(2)
        }
    }
}

fn parse_file(path: &str) -> ExitCode {
    let source = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("axle: could not read '{path}': {error}");
            return ExitCode::FAILURE;
        }
    };

    match axle_parser::parse(&source) {
        Ok(program) => {
            println!("Parsed {} function(s) from {path}", program.functions.len());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("axle: {path}:{}:{}: {error}", error.line, error.column);
            ExitCode::FAILURE
        }
    }
}
