//! Prints the exact script Ezzio gives bash to check a computer (`probe`) or
//! to install tools (`install basics claude node`), for the fresh-computer
//! workflow.

use ezzio_core::machine::{in_wsl, install_script, Tool, PROBE};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let script = match args.first().map(String::as_str) {
        Some("probe") => PROBE.to_string(),
        Some("install") => {
            let tools: Vec<Tool> = args[1..].iter().map(|t| serde_json::from_value(serde_json::json!(t)).expect("basics, claude or node")).collect();
            install_script(&tools)
        }
        _ => panic!("probe, or install <tools>"),
    };
    print!("{}", in_wsl("", &script).args.last().expect("the script"));
}
