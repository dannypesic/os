#![no_std]
#![no_main]

mod io;

use crate::io::print::_print;

use core::arch::global_asm;
use core::panic::PanicInfo;

// All Assembly files are added here to be included into the build.
global_asm!(include_str!("entry.S"));

/// The initial Rust code called from entry.S, handling the kernel.
/// `#[no_mangle]` keeps name as exactly `main` and `extern "C"` gives
///  it an assembly-callable convention. Returns `!` (never) since the kernel doesn't return.
#[no_mangle]
pub extern "C" fn rust_main() -> ! {
    println!("Hello, world!");
    println!("My toolchain works!");

    loop {
        unsafe { core::arch::asm!("wfi") };
    }
}

/// Since project is `no_std`, custom panic handler is required.
///
/// It currently loops forever. In the future, will print errors.
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    println!("  _  _______ ____  _   _ _____ _       ____   _    _   _ ___ ____   _ ");
    println!(" | |/ / ____|  _ \\| \\ | | ____| |     |  _ \\ / \\  | \\ | |_ _/ ___| | |");
    println!(" | ' /|  _| | |_) |  \\| |  _| | |     | |_) / _ \\ |  \\| || | |     | |");
    println!(" | . \\| |___|  _ <| |\\  | |___| |___  |  __/ ___ \\| |\\  || | |___  |_|");
    println!(" |_|\\_\\_____|_| \\_\\_| \\_|_____|_____| |_| /_/   \\_\\_| \\_|___\\____| (_)");
    println!("                                                                      ");
    println!("panicked: {}", _info.message());

    if let Some(location) = _info.location() {
        println!("fatal error occurred in {} at line {}", location.file(), location.line());
    }
    loop {}
}
