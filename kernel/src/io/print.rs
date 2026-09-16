//! Helper for `print!()` and `println!()` over UART.
//! Macros require crate::print::_print to be imported.
use core::fmt::{self, Write};
use crate::io::uart::UART;

pub fn _print(args: fmt::Arguments) {
    UART.get().write_fmt(args).unwrap();
}

/// Writes to UART without respecting spinlocks.
/// Only used for panic information. Use format_args!
pub unsafe fn force_print(args: fmt::Arguments) {
    let _ = (*UART.force_take()).write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {
        $crate::_print(format_args!($($arg)*));
    };
}

#[macro_export]
macro_rules! println {
    () => {
        $crate::print!("\n")
    };

    ($fmt:expr) => {
        $crate::print!(concat!($fmt, "\n"))
    };

    ($fmt:expr, $($arg:tt)*) => {
        $crate::print!(concat!($fmt, "\n"), $($arg)*)
    };
}
