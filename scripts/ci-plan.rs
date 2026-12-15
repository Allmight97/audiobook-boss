#[path = "../crates/xtask/src/plan_core.rs"]
pub mod plan_core;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().is_some_and(|arg| arg == "plan") {
        args.next();
    }
    plan_core::run(std::path::Path::new("."), &args.collect::<Vec<_>>())
}
