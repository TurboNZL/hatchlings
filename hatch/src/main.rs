mod api;
mod commands;
mod mcp;
mod remote;
mod resolve;
mod store;

use std::env;
use std::path::{Path, PathBuf};

const HELP: &str = "hatch — small tested modules for your agent

  hatch search [words]          find hatchlings
  hatch show <name>...          details and source
  hatch add <name>... [--force] add to the cargo project in this folder
  hatch add <name> --use theme=<other>  swap in another module for a slot
  hatch publish <dir>...        build, test and store the module in each folder
  hatch publish --breaking <dir>...  allow an update that takes something away
  hatch sync                    fetch shared modules
  hatch submit <name>...        propose your modules, one pull request each
  hatch save <name>             remember one
  hatch saved                   list what you saved
  hatch mcp                     serve agents over MCP";

fn run(args: &[String]) -> store::Result<String> {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("search") => commands::search(&rest.join(" ")),
        Some("show") => commands::show(rest),
        Some("add") => {
            let (mut names, mut uses, mut force) = (Vec::new(), Vec::new(), false);
            let mut args = rest.iter();
            while let Some(a) = args.next() {
                match a.as_str() {
                    "--force" => force = true,
                    "--use" => {
                        let pair = args.next().and_then(|p| p.split_once('=')).ok_or("--use takes alias=module")?;
                        uses.push((pair.0.to_string(), pair.1.to_string()));
                    }
                    _ => names.push(a.clone()),
                }
            }
            if names.is_empty() {
                return Err("add what?".into());
            }
            commands::add(&names, &uses, Path::new("."), force)
        }
        Some("sync") => remote::sync(),
        Some("submit") if !rest.is_empty() => remote::submit(rest),
        Some("verify") => remote::verify(Path::new(rest.first().ok_or("verify which registry folder?")?)),
        Some("export") if rest.len() > 1 => {
            let written = remote::export(&rest[1..], Path::new(&rest[0]))?;
            Ok(format!("wrote {} modules", written.len()))
        }
        Some("publish") => {
            let mut report = String::new();
            let breaking = rest.iter().any(|a| a == "--breaking");
            for dir in rest.iter().filter(|a| *a != "--breaking") {
                let h = store::publish(&PathBuf::from(dir), breaking)?;
                report.push_str(&format!("{} {} ({} tests)\n", h.manifest.name, commands::short(&h.id), h.tests));
            }
            Ok(report)
        }
        Some("save") => commands::save(rest.first().ok_or("save what?")?),
        Some("saved") => commands::saved(),
        _ => Ok(HELP.into()),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "mcp") {
        return mcp::serve();
    }
    match run(&args) {
        Ok(text) => println!("{}", text.trim_end()),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
