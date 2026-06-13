use crate::arch::riscv::{r_scause, r_sepc, r_time, w_sepc, w_stimecmp, w_stvec};
use crate::println;

unsafe extern "C" {
    /// Defined in kernelvec.S, included via global_asm! in main.rs.
    fn kernelvec();
}

/// Installs `kernelvec` into each hart's stvec
pub fn trapinithart() {
    w_stvec(kernelvec as *const () as usize);
}

/// Handles traps while in kernel mode
#[unsafe(no_mangle)]
pub extern "C" fn kerneltrap() {
    let scause: usize = r_scause();
    println!("Trap occured!");

    match trap_cause(scause) {
        KInterruptType::Timer => {
            println!("Timer Interrupt!");
        }
        KInterruptType::Device => {
            println!("Device Interrupt!");
        }
        KInterruptType::Unknown => {
            println!("Unknown Interrupt!");
            if scause == 9 { // ecall for testing
                println!("Let me increment your sepc (you are welcome).");
                w_sepc(r_sepc() + 4);
            }
        }
    }

}

enum KInterruptType {
    Timer,
    Device,
    Unknown,
}
fn trap_cause(scause: usize) -> KInterruptType {

    // Timer interrupt
    if scause == 0x8000000000000005 {
        w_stimecmp(r_time() + crate::boot::TIMER_INTR_RATE);
        return KInterruptType::Timer;
    }
    // External device
    if scause == 0x8000000000000009 {
        return KInterruptType::Device
    }

    KInterruptType::Unknown
}