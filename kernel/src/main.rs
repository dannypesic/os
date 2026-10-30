#![no_std]
#![no_main]
pub mod arch;
pub mod boot;
pub mod io;
pub mod klib;
pub mod memory;
pub mod obj;
pub mod process;
pub mod trap;

use crate::io::print::{_print, force_print};
use crate::process::cpu::Cpu;
use crate::process::scheduler::scheduler;

use crate::arch::riscv::r_tp;
use crate::klib::AlignedBuffer;
use crate::memory::kalloc::init_mem_pages;
use crate::memory::virtual_mem::{kvm_init, kvm_init_hart};
use crate::obj::ramfs;
use crate::process::spinlock::SpinCell;
use crate::process::{spawn, ProcessStatus, PROCESS_TABLE};
use crate::trap::kerneltrap::kernel_trap_handler_install;
use core::arch::global_asm;
use core::panic::PanicInfo;

// All Assembly files are added here to be included into the build.
global_asm!(include_str!("boot/entry.S"));
global_asm!(include_str!("trap/kernelvec.S"));
global_asm!(include_str!("trap/trampoline.S"));
global_asm!(include_str!("process/context_switch.S"));

/// The initial Rust code called from entry.S, handling the kernel.
/// `#[no_mangle]` keeps name as exactly `main` and `extern "C"` gives
///  it an assembly-callable convention. Returns `!` (never) since the kernel doesn't return.
#[unsafe(no_mangle)]
pub extern "C" fn main() -> ! {
    static MAIN_STARTED: SpinCell<bool> = SpinCell::new(false);

    // spacing for visibility
    println!("");

    if r_tp() == 0 {
        init_mem_pages();
        kvm_init().unwrap();
        kvm_init_hart();
        kernel_trap_handler_install();

        ramfs::init().expect("failed to initialize ramfs");
        println!("ramfs: initialized root directory");

        static INIT_IMG: AlignedBuffer<
            { include_bytes!("../../target/riscv64gc-unknown-none-elf/release/init").len() },
        > = AlignedBuffer(*include_bytes!(
            "../../target/riscv64gc-unknown-none-elf/release/init"
        )); // todo use a macro instead of hardcoding
        let initpid = spawn(INIT_IMG.as_slice()).unwrap();
        unsafe { (*Cpu::get_current_cpu()).proc_idx = Some(initpid) };
        {
            PROCESS_TABLE[initpid].get().process_status = ProcessStatus::Runnable;
            *MAIN_STARTED.get() = true;
        }
        unsafe {
            scheduler();
        }
    } else {
        loop {
            if *MAIN_STARTED.get() == true {
                break;
            }
        }
        kvm_init_hart();
        kernel_trap_handler_install();
        unsafe {
            scheduler();
        }
    }
}

/// Since project is `no_std`, custom panic handler is required.
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe {
        force_print(format_args!("\nKERNEL PANIC!\n{}\n", _info.message()));

        if let Some(location) = _info.location() {
            force_print(format_args!(
                "fatal error occurred in {} at line {} of kernel src\n",
                location.file(),
                location.line()
            ));
        }
    }

    loop {}
}
