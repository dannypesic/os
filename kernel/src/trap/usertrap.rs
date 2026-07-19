use crate::arch::riscv::{intr_off, intr_on, r_scause, r_sepc, r_sstatus, r_time, r_tp, w_sepc, w_sstatus, w_stimecmp, w_stvec};
use crate::memory::TRAMPOLINE;
use crate::memory::virtual_mem::{make_satp, walk_addr};
use crate::println;
use crate::trap::kerneltrap::kernel_trap_handler_install;
use crate::process::Process;


unsafe extern "C" {
    /// Physical address of user trap handler. Defined in trampoline.S, included via global_asm! in main.rs.
    pub fn uservec();

    /// Physical address of trampoline section containing the user trap handler.
    /// The virtual address is TRAMPOLINE.
    pub fn trampoline();


    /// Physical address of the return to user space from the trap handler, defined in trampoline.S.
    pub fn userret();
}


pub fn user_trap_handler_install() {
    // TRAMPOLINE is the virtual address of the page,
    // uservec - trampoline gives the offset of uservec within the trampoline section,
    // which should be 0 here.
    w_stvec(TRAMPOLINE + (uservec as *const () as usize - trampoline as *const () as usize));
}

const SSTATUS_SPP: usize = 1 << 8;
const SSTATUS_SPIE: usize = 1 << 5;

/// Called by `trampoline.S` to handle user traps. Returns the user satp in a0.
pub fn user_trap() -> usize {

    if r_sstatus() & SSTATUS_SPP != 0 { panic!("user trap occured from S mode")}

    kernel_trap_handler_install(); // Install kernel trap vector

    let proc = Process::current();

    unsafe {
        (*(*proc).trapframe).epc = r_sepc();
    }

    match r_scause() {
        8 => {
            println!("user trap syscall");
            unsafe {
                (*(*proc).trapframe).epc += 4; // increment past ecall
            }

            // interrupts can now safely be enabled, and the syscall can be processed.
            intr_on();

            unsafe {
                // Kernel println! syscall ABI:
                // a0: syscall num (1)
                // a1: user pointer to str
                // a2: len
                let num = (*(*proc).trapframe).a0;
                if num == 1 {
                    // note: this is very unoptimized because i dont want to create the copyin yet (lazy :D )

                    let user_ptr = (*(*proc).trapframe).a1;

                    // magic num: max length for copied string is 64
                    let len = (*(*proc).trapframe).a2;

                    let mut buf: [u8; 64] = [0; 64];
                    let mut idx: usize = 0;
                    loop {
                        if idx >= len || idx == 64 { break; } // so we print whatever can fit in if it overflows
                        match walk_addr((*proc).pagetable, user_ptr + idx) {
                            Ok(val) => {
                                buf[idx] = *(val as *const u8);
                            }
                            Err(msg) => {
                                println!("{}", msg);
                                println!("message from syscall until walk error:");
                                break;
                            }
                        }
                        idx += 1;
                    }
                    println!("{}", core::str::from_utf8_unchecked(&buf[..idx]));
                } else {
                    println!("unknown syscall num {}", num);
                }
            }


        }
        0x8000000000000005 => {
            w_stimecmp(r_time() + crate::boot::TIMER_INTR_RATE);
            // timer interrupt, give to scheduler later
        }
        _ => {
            // todo
            println!("user trap that wasn't a syscall");
        }
    }

    prepare_user_return(proc)

}

/// Disables interrupts, installs user trap handler, sets tp, and writes sepc for the given process.
/// Returns the user SATP in a0.
pub fn prepare_user_return(proc: *mut Process) -> usize {
    intr_off();
    user_trap_handler_install();

    unsafe {
        (*(*proc).trapframe).hartid = r_tp();
    }

    // Set previous privilege to user and enables interrupts on sret.
    w_sstatus(
        (r_sstatus() & !SSTATUS_SPP) | SSTATUS_SPIE,
    );
    unsafe {
        // sret to user's epc
        w_sepc((*(*proc).trapframe).epc);
        make_satp((*proc).pagetable)
    }
}