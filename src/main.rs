use std::env;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 || !args[1].ends_with(".csv") {
        anyhow::bail!("Usage: cargo run -- <csv_file>")
    }

    ledger::engine::Engine::run(&args[1])
}
