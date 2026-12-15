use std::path::PathBuf;

use krang_desktop::app::{self, Options, selftest};
use krang_desktop::shell::{only, store};

const USAGE: &str = "usage: krang-desktop [--layout <file>]... [--fresh]";

fn main() -> iced::Result {
    // Started under the name `kd`, this program is the pane tool: it sends
    // one request to the running app and exits.
    let mut started_as = std::env::args();
    if krang_desktop::kd::cli::invoked_as_kd(started_as.next().as_deref()) {
        let args: Vec<String> = started_as.collect();
        std::process::exit(krang_desktop::kd::cli::run(&args));
    }
    // With this flag, the program is the Local chat agent for one turn.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(krang_desktop::chat::local::HELPER_FLAG) {
        std::process::exit(krang_desktop::chat::local::run_helper(&args[1..]));
    }
    // With this one, it checks that a model is on this Mac and becomes the
    // agent that calls it.
    if args.first().map(String::as_str) == Some(krang_desktop::chat::stay::GUARD_FLAG) {
        std::process::exit(krang_desktop::chat::stay::run_guard(&args[1..]));
    }
    selftest::mark_process_start();
    let mut options = Options {
        selftest: selftest::Plan::from_env(),
        ..Options::default()
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--layout" => match args.next() {
                Some(path) => options.layouts.push(PathBuf::from(path)),
                None => {
                    eprintln!("{USAGE}");
                    std::process::exit(2);
                }
            },
            "--fresh" => options.fresh = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            other => match other.strip_prefix("--layout=") {
                Some(path) => options.layouts.push(PathBuf::from(path)),
                None => {
                    eprintln!("krang-desktop: unknown argument {other}\n{USAGE}");
                    std::process::exit(2);
                }
            },
        }
    }
    // Held until the window closes. A folder that cannot be locked is no
    // reason to refuse to start.
    let _claim = match store::state_dir().map(|dir| only::claim(&dir)) {
        Some(Ok(None)) => {
            only::tell();
            std::process::exit(1);
        }
        Some(Ok(claim)) => claim,
        Some(Err(error)) => {
            eprintln!("krang-desktop: the state folder could not be claimed: {error}");
            None
        }
        None => None,
    };
    app::run(options)
}
