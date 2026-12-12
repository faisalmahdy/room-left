//! Prints, as JSON, what Room Left would show for a saved snapshot right now.
//!
//!     cargo run -p roomleft-core --example view -- "%APPDATA%\io.github.faisalmahdy.sisa\state.json"
//!
//! Handy for checking the wording and the rules against real readings without
//! opening the app.

use chrono::{Local, Utc};
use roomleft_core::view::present;
use roomleft_core::Snapshot;

fn main() {
    let path = std::env::args().nth(1).expect("give the path to a state.json");
    let text = std::fs::read_to_string(&path).expect("could not read the file");
    let snapshot: Snapshot = serde_json::from_str(&text).expect("not a Room Left snapshot");
    let view = present(&snapshot.normalised(), Utc::now(), *Local::now().offset());
    println!("{}", serde_json::to_string_pretty(&view).unwrap());
}
