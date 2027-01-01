//! Room Left's core: what a usage reading is, how the official CLIs' reports are read,
//! and the rules that decide what may be shown. Nothing here touches the disk,
//! the network or the clock, so every rule is testable from captured fixtures.

pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod forecast;
pub mod format;
pub mod grok;
pub mod model;
pub mod pace;
pub mod phone;
pub mod view;

pub use model::*;
