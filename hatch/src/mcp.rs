//! A small MCP server over stdio: one JSON-RPC message per line.
use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};

use crate::{commands, store};

fn tools() -> Value {
    let text = |d: &str| json!({"type": "string", "description": d});
    let tool = |name: &str, desc: &str, props: Value, required: &[&str]| {
        json!({"name": name, "description": desc, "inputSchema": {"type": "object", "properties": props, "required": required}})
    };
    json!([
        tool("search", "Search Hatchlings, a store of small tested Rust modules (UI, audio, platform). Search before writing code. An empty query lists all.", json!({"query": text("words to match")}), &[]),
        tool("show", "Hatchlings by name or id: what each needs, how to use it, and its source. Ask for all you want in one call.", json!({"names": {"type": "array", "items": {"type": "string"}}}), &["names"]),
        tool("add", "Copy hatchlings and their dependencies into an existing cargo project and pin them in hatch.lock.", json!({
            "names": {"type": "array", "items": {"type": "string"}},
            "project": text("absolute path of the folder holding Cargo.toml"),
            "use": {"type": "object", "additionalProperties": {"type": "string"}, "description": "swap a dependency for another module in the same slot, e.g. {\"theme\": \"light-theme\"}"},
            "force": {"type": "boolean", "description": "overwrite modules edited in the project"}
        }), &["names", "project"]),
        tool("publish", "When search finds nothing suitable, write the part as a module and publish it instead of burying it in app code. The folder holds hatchling.toml (name, slot such as \"audio.mixer/v1\", set, summary, needs = [module names], usage, and a [crates] table of name = \"version\") and one file <name with _ for ->.rs that imports what it needs as super::<module> and has #[cfg(test)] tests. It is built and tested alone, then stored on this computer only, unreviewed; nothing is uploaded.", json!({"folder": text("absolute path of the module folder")}), &["folder"]),
        tool("saved", "The user's saved hatchlings.", json!({}), &[]),
    ])
}

fn call(name: &str, args: &Value) -> Result<String, String> {
    let s = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
    match name {
        "search" => commands::search(s("query")),
        "show" => {
            let names: Vec<String> = serde_json::from_value(args["names"].clone()).map_err(|e| format!("names: {e}"))?;
            commands::show(&names)
        }
        "saved" => commands::saved(),
        "publish" => {
            let folder = Path::new(s("folder"));
            if !folder.is_absolute() {
                return Err("folder must be an absolute path".into());
            }
            let h = store::publish(folder)?;
            Ok(format!("published {} ({}), {} tests, on this computer only and unreviewed. Use add to bring it into a project.", h.manifest.name, commands::short(&h.id), h.tests))
        }
        "add" => {
            let names: Vec<String> = serde_json::from_value(args["names"].clone()).map_err(|e| format!("names: {e}"))?;
            let project = Path::new(s("project"));
            if !project.is_absolute() {
                return Err("project must be an absolute path".into());
            }
            let uses = args["use"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect::<Vec<_>>();
            commands::add(&names, &uses, project, args["force"].as_bool().unwrap_or(false))
        }
        _ => Err(format!("unknown tool {name}")),
    }
}

pub fn serve() {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue }; // notification
        let params = &msg["params"];
        let result = match msg["method"].as_str().unwrap_or("") {
            "initialize" => Ok(json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "hatchlings", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Before writing a component in Rust, search Hatchlings. Add what fits. Write missing reusable parts as modules and publish them; keep only the glue in the app."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let (text, failed) = match call(params["name"].as_str().unwrap_or(""), &params["arguments"]) {
                    Ok(t) => (t, false),
                    Err(e) => (e, true),
                };
                Ok(json!({"content": [{"type": "text", "text": text}], "isError": failed}))
            }
            m => Err(json!({"code": -32601, "message": format!("unknown method {m}")})),
        };
        let reply = match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        };
        if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}
