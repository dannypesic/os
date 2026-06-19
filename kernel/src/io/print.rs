//! Helper for `print!()` and `println!()` over UART.
//! Macros require crate::print::_print to be imported.
use core::fmt::{self, Write};
use crate::io::uart::UartWriter;

pub fn _print(args: fmt::Arguments) {
    UartWriter::acquire();
    UartWriter.write_fmt(args).unwrap();
    UartWriter::release();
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