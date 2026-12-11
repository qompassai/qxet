//! qxet-serve: the serving binary for the qxet content-addressed
//! store. Faces: `mcp` (stdio, modern era only), `a2a` (HTTP
//! JSON-RPC), `serve` (both). Derived-artefact verbs: `tools-list`,
//! `card`, `server-json`, `server-card`. Store verbs (`init`,
//! `put`, `get`, `list`, `verify`, `gc`) run the same shared
//! dispatch the MCP tools and A2A tasks run — no face forks an
//! operation.
//!
//! Configuration (the serve face's own surface) resolves by the
//! fleet XDG standard: per-user XDG config by default, rootless;
//! system-wide XDG dirs only under `--system-dirs` /
//! `QXET_SYSTEM_DIRS`. See src/config.rs for the precedence
//! order. Flags accepted by the face and store verbs:
//! `--store <path>`, `--bind <addr>`, `--system-dirs`.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::exit;

use qxet_serve::config::{self, Overrides};
use qxet_serve::dispatch::{self, ServeDefaults};
use serde_json::{json, Value};

fn print_value(v: &Value, pretty: bool) {
    let text = if pretty {
        serde_json::to_string_pretty(v)
    } else {
        serde_json::to_string(v)
    };
    println!("{}", text.unwrap());
}

/// Parsed trailing arguments: positionals plus the serve flags.
struct Args {
    positional: Vec<String>,
    store: Option<PathBuf>,
    bind: Option<String>,
    system_dirs: bool,
    apply: bool,
    out: Option<String>,
    out_dir: Option<String>,
}

fn parse_args(rest: &[String]) -> Result<Args, String> {
    let mut args = Args {
        positional: Vec::new(),
        store: None,
        bind: None,
        system_dirs: false,
        apply: false,
        out: None,
        out_dir: None,
    };
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].as_str();
        let take_value = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            rest.get(*i)
                .cloned()
                .ok_or_else(|| format!("flag {arg} needs a value"))
        };
        match arg {
            "--store" => args.store = Some(PathBuf::from(take_value(&mut i)?)),
            "--bind" => args.bind = Some(take_value(&mut i)?),
            "--out" => args.out = Some(take_value(&mut i)?),
            "--out-dir" => args.out_dir = Some(take_value(&mut i)?),
            "--system-dirs" => args.system_dirs = true,
            "--apply" => args.apply = true,
            _ if arg.starts_with("--") => return Err(format!("unknown flag {arg}")),
            _ => args.positional.push(arg.to_string()),
        }
        i += 1;
    }
    Ok(args)
}

/// Resolve the serve configuration from flags + environment +
/// XDG config files, and the dispatch defaults from it.
fn resolve(args: &Args) -> Result<(config::Resolved, ServeDefaults), String> {
    let overrides = Overrides {
        bind: args.bind.clone(),
        store: args.store.clone(),
        system_dirs: if args.system_dirs { Some(true) } else { None },
    };
    let resolved = config::load(&overrides)?;
    let defaults = ServeDefaults {
        store: resolved.store.clone(),
    };
    Ok((resolved, defaults))
}

/// Run one store verb through the shared dispatch and print the
/// JSON result; a typed failure prints its payload to stderr.
fn run_tool(defaults: &ServeDefaults, name: &str, arguments: Value) -> i32 {
    match dispatch::dispatch(defaults, name, &arguments) {
        Ok(value) => {
            print_value(&value, true);
            0
        }
        Err(e) => {
            eprintln!("{}", e.to_payload());
            1
        }
    }
}

fn usage() -> i32 {
    eprintln!(
        "usage: qxet-serve <mcp|a2a|serve|tools-list|card|server-json|server-card|selftest|init|put|get|list|verify|gc> ..."
    );
    2
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() < 2 {
        exit(usage());
    }
    let args = match parse_args(&argv[2..]) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("qxet-serve: {e}");
            exit(2);
        }
    };
    let rc = match argv[1].as_str() {
        "tools-list" => {
            print_value(&qxet_serve::mcp::tools_list_json(), true);
            0
        }
        "card" => {
            // The committed card: generated from the live tool
            // list, A2A interface at its default bind (the A2A
            // server re-stamps its own URL when it serves the card).
            print_value(&qxet_serve::card::agent_card(None), true);
            0
        }
        "server-json" => {
            print_value(&qxet_serve::card::server_json(), true);
            0
        }
        "server-card" => {
            print_value(&qxet_serve::card::server_card(), true);
            0
        }
        "selftest" => {
            let report = dispatch::run_selftest();
            if let Some(checks) = report["checks"].as_array() {
                for c in checks {
                    println!(
                        "{} {} — {}",
                        if c["ok"] == json!(true) {
                            "PASS"
                        } else {
                            "FAIL"
                        },
                        c["name"].as_str().unwrap_or(""),
                        c["detail"].as_str().unwrap_or("")
                    );
                }
            }
            if report["pass"] == json!(true) {
                println!("SELFTEST: ALL PASS");
                0
            } else {
                println!("SELFTEST: {} FAILURES", report["failures"]);
                1
            }
        }
        "mcp" => match resolve(&args) {
            Ok((_cfg, defaults)) => qxet_serve::mcp::run_blocking(false, None, defaults),
            Err(e) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "a2a" => match resolve(&args) {
            Ok((cfg, defaults)) => {
                let bind = args
                    .positional
                    .first()
                    .map(String::as_str)
                    .unwrap_or(&cfg.bind);
                match qxet_serve::a2a::serve(Some(bind), &defaults) {
                    Ok(()) => 0,
                    Err(e) => {
                        eprintln!("qxet-serve a2a: {e}");
                        1
                    }
                }
            }
            Err(e) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "serve" => match resolve(&args) {
            Ok((cfg, defaults)) => {
                let bind = args
                    .positional
                    .first()
                    .map(String::as_str)
                    .unwrap_or(&cfg.bind)
                    .to_string();
                qxet_serve::mcp::run_blocking(true, Some(&bind), defaults)
            }
            Err(e) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "init" => match (resolve(&args), args.positional.first()) {
            (Ok((_cfg, defaults)), Some(dir)) => {
                run_tool(&defaults, "store_init", json!({"dir": dir}))
            }
            (Ok(_), None) => {
                eprintln!("usage: qxet-serve init <dir>");
                2
            }
            (Err(e), _) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "put" => match (resolve(&args), args.positional.first()) {
            (Ok((_cfg, defaults)), Some(file)) => {
                run_tool(&defaults, "store_put", json!({"path": file}))
            }
            (Ok(_), None) => {
                eprintln!("usage: qxet-serve put <file>");
                2
            }
            (Err(e), _) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "get" => match (resolve(&args), args.positional.first()) {
            (Ok((_cfg, defaults)), Some(id)) => {
                let mut arguments = json!({"id": id});
                if let Some(out) = &args.out {
                    arguments["out"] = json!(out);
                }
                if let Some(out_dir) = &args.out_dir {
                    arguments["out_dir"] = json!(out_dir);
                }
                run_tool(&defaults, "store_get", arguments)
            }
            (Ok(_), None) => {
                eprintln!("usage: qxet-serve get <id> [--out <path>|--out-dir <dir>]");
                2
            }
            (Err(e), _) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "list" => match resolve(&args) {
            Ok((_cfg, defaults)) => run_tool(&defaults, "store_list", json!({})),
            Err(e) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "verify" => match resolve(&args) {
            Ok((_cfg, defaults)) => run_tool(&defaults, "store_verify", json!({})),
            Err(e) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        "gc" => match resolve(&args) {
            Ok((_cfg, defaults)) => run_tool(&defaults, "store_gc", json!({"apply": args.apply})),
            Err(e) => {
                eprintln!("qxet-serve: {e}");
                1
            }
        },
        _ => usage(),
    };
    exit(rc);
}
