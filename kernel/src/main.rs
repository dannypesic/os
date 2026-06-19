#![no_std]
#![no_main]
pub mod arch;
pub mod boot;
pub mod io;
pub mod trap;
pub mod process;

use crate::io::print::_print;

use core::arch::{asm, global_asm};
use core::panic::PanicInfo;
use crate::arch::riscv::{intr_on, r_tp};

// All Assembly files are added here to be included into the build.
global_asm!(include_str!("boot/entry.S"));
global_asm!(include_str!("trap/kernelvec.S"));


/// The initial Rust code called from entry.S, handling the kernel.
/// `#[no_mangle]` keeps name as exactly `main` and `extern "C"` gives
///  it an assembly-callable convention. Returns `!` (never) since the kernel doesn't return.
#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    intr_on();
    trap::kerneltrap::trapinithart();
    println!("Hello, world!");
    println!("My toolchain works!");
    unsafe { asm!("ecall"); }
    println!("I'm back home!");

    println!("im {}!", r_tp());
    println!("im finna ecall again");
    unsafe { asm!("ecall"); }
    println!("I'm back home!");


    loop {
        unsafe { asm!("wfi") };
    }
}

/// Since project is `no_std`, custom panic handler is required.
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
        println!("fatal error occurred in {} at line {} of kernel src", location.file(), location.line());
    }
    loop {}
}
