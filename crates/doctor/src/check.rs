//! The checks and their groups live in core (`sidestick_core::check`), so a setup notice can say which check found it
//! (its toast's story). Re-exported here, where the doctor's code names them.

pub use sidestick_core::check::{Check, Group};
