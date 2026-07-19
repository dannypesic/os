#![no_std]
#![no_main]
pub mod arch;
pub mod boot;
pub mod io;
pub mod trap;
pub mod process;
pub mod memory;
pub mod klib;

use crate::io::print::_print;

use core::arch::{asm, global_asm};
use core::panic::PanicInfo;
use crate::arch::riscv::{r_tp};
use crate::memory::kalloc::{init_mem_pages};
use crate::memory::virtual_mem::{kvm_init, kvm_init_hart};
use crate::process::run_user_proc_test;
use crate::process::spinlock::SpinCell;
use crate::trap::kerneltrap::kernel_trap_handler_install;

// All Assembly files are added here to be included into the build.
global_asm!(include_str!("boot/entry.S"));
global_asm!(include_str!("trap/kernelvec.S"));
global_asm!(include_str!("trap/trampoline.S"));

global_asm!(include_str!("process/initcode.S")); // process testing



/// The initial Rust code called from entry.S, handling the kernel.
/// `#[no_mangle]` keeps name as exactly `main` and `extern "C"` gives
///  it an assembly-callable convention. Returns `!` (never) since the kernel doesn't return.
#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {

    static MAIN_STARTED: SpinCell<bool> = SpinCell::new(false);

    if r_tp() == 0 {

        init_mem_pages();
        kvm_init().unwrap();
        kvm_init_hart();
        kernel_trap_handler_install();

        // println!("pages before: {}", get_free_pages());
        // let x = alloc_page().unwrap();
        //
        // println!("pages during: {}", get_free_pages());
        // free_page(x).unwrap();
        // println!("pages after: {}", get_free_pages());
        *MAIN_STARTED.get() = true;

        println!("lets test this john!");
        run_user_proc_test().unwrap();
    } else {
        loop {
            if *MAIN_STARTED.get() == true { break; }
        }
        kvm_init_hart();
        kernel_trap_handler_install();

    }

    // println!("Hello, world!");
    // unsafe { asm!("ecall"); }
    // println!("I'm back home!");

    loop {
        unsafe { asm!("wfi") };
    }
}


/// Since project is `no_std`, custom panic handler is required.
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // i need to make this override any UART locks or else panic wont work when a core holds it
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
