use std::env;

fn main() {
    let mut args = env::args();
    let _program = args.next();

    match (args.next(), args.next()) {
        (Some(argument), None) if argument == "--version" => {
            println!("Axle compiler 0.1.0");
        }
        _ => {
            println!("Usage: axle [--version]");
        }
    }
}
