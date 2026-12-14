//! Draws Bedrock server forms without the game, through Cinnabar's JSON-UI engine.
//! Every command prints one JSON document per line on stdout; `cli.rs` lists the flags.

mod cli;
mod client;
mod controls;
mod fonts;
mod forms;
mod interact;
mod packs;
mod render;
mod report;
mod rules;
mod screen;

use serde_json::json;

/// Resolving nested controls recurses deeply, more than the 1 MB main stack on Windows takes.
const STACK_BYTES: usize = 256 * 1024 * 1024;

fn main() {
    let run = std::thread::Builder::new().stack_size(STACK_BYTES).spawn(cli::run).expect("start a thread");
    match run.join() {
        Ok(Ok(())) => {}
        Ok(Err(message)) => {
            println!("{}", json!({"error": message}));
            std::process::exit(1);
        }
        Err(_) => std::process::exit(101), // the panic message is on stderr
    }
}
