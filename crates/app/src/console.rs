//! The engine's console lines, never waited for while the GUI is attached. A classic console blocks every write while a
//! selection is open in it (QuickEdit): written from the engine's thread, that froze vJoy and the keys until the
//! selection ended. With the GUI, the lines go through a printer thread of their own, dropped when it's behind (the
//! session log keeps them all); the twice-a-second status line isn't written at all. The CLI's `run` prints as before:
//! a developer tool, its console its only view.

use std::io::{self, Write};
use std::sync::OnceLock;
use std::sync::mpsc::{SyncSender, sync_channel};

/// Lines waiting for a blocked console before new ones are dropped.
const BEHIND: usize = 64;

static PRINTER: OnceLock<SyncSender<String>> = OnceLock::new();

/// The GUI is attached: from now on, lines go through the printer thread. Once per process.
pub fn through_printer() {
    PRINTER.get_or_init(|| {
        let (tx, rx) = sync_channel::<String>(BEHIND);
        let _ = std::thread::Builder::new()
            .name("console".into())
            .spawn(move || {
                for text in rx {
                    // Never `print!`: it panics when the console is gone (a logoff, EDGE_CASES E5).
                    let mut out = io::stdout();
                    let _ = out.write_all(text.as_bytes());
                    let _ = out.flush();
                }
            });
        tx
    });
}

/// Whether the GUI is attached (no status line then).
pub fn quiet() -> bool {
    PRINTER.get().is_some()
}

/// Prints `text` as it is (its own `\r`, `\n` and escapes): through the printer with the GUI, never waiting.
pub fn print(text: String) {
    match PRINTER.get() {
        // Full (the console blocked) or the printer gone: dropped, the session log has it.
        Some(tx) => drop(tx.try_send(text)),
        None => {
            print!("{text}");
            let _ = io::stdout().flush();
        }
    }
}
