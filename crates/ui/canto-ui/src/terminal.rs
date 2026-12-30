//! An opt-in PTY for local desktop hosts. No shell is spawned on import.
//! Launch only trusted programs chosen by the user. Never feed UI source to it.
pub use canto_terminal::Terminal;
pub use canto_terminal::{Screen, TerminalColor, TerminalSelection};
