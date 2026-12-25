use std::{env, fs, process};

fn main() {
    let args: Vec<_> = env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: timestamp-helper-packer <core-module.wasm> <component.wasm>");
        process::exit(2);
    }
    let module = match fs::read(&args[1]) {
        Ok(module) => module,
        Err(error) => {
            eprintln!("could not read {}: {error}", args[1]);
            process::exit(1);
        }
    };
    let component = match wit_component::ComponentEncoder::default()
        .module(&module)
        .and_then(|encoder| encoder.validate(true).encode())
    {
        Ok(component) => component,
        Err(error) => {
            eprintln!("could not wrap the Sunbird plugin component: {error:#}");
            process::exit(1);
        }
    };
    if let Err(error) = fs::write(&args[2], component) {
        eprintln!("could not write {}: {error}", args[2]);
        process::exit(1);
    }
}
