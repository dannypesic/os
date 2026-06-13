use crate::arch::riscv::{r_scause, r_sepc, w_sepc, w_stvec};
use crate::println;

unsafe extern "C" {
    // Defined in kernelvec.S, included via global_asm! in main.rs.
    fn kernelvec();
}

pub fn trapinithart() {
    w_stvec(kernelvec as *const () as usize);
}

#[unsafe(no_mangle)]
pub extern "C" fn kerneltrap() {
    let scause: usize = r_scause();
    println!("Trap occured!");
    println!("Cause: {}", scause);
    println!("Let me increment your sepc (you are welcome)");
    w_sepc(r_sepc() + 4);
}

