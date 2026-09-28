use crate::arch::riscv::{
    intr_off, r_scause, r_sepc, r_sstatus, r_time, r_tp, w_sepc, w_sstatus, w_stimecmp, w_stvec,
};
use crate::memory::TRAMPOLINE;
use crate::println;
use crate::process::cpu::Cpu;
use crate::process::syscall::syscall;
use crate::process::{context_switch, Process, ProcessStatus};
use crate::trap::kerneltrap::kernel_trap_handler_install;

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
    if r_sstatus() & SSTATUS_SPP != 0 {
        panic!("user trap occured from S mode")
    }
    let scause = r_scause();
    kernel_trap_handler_install();

    {
        let mut proc = Process::current().get();
        proc.trapframe().epc = r_sepc();
    }

    match scause {
        8 => {
            {
                let mut proc = Process::current().get();
                println!("user trap syscall");
                proc.trapframe().epc += 4; // increment past ecall
            }
            syscall()
        }
        0x8000000000000005 => {
            w_stimecmp(r_time() + crate::boot::TIMER_INTR_RATE);
            println!("tint");
            let proc_cell = Process::current();

            unsafe {
                let proc = proc_cell.manually_acquire();
                (*proc).process_status = ProcessStatus::Runnable;
                context_switch(
                    &raw mut (*proc).context,
                    &raw const (*Cpu::get_current_cpu()).context,
                );
                proc_cell.manually_release();
            }
        }
        _ => {
            // todo
            println!("user trap that wasn't a syscall");
        }
    }

    prepare_user_return()
}

/// Disables interrupts, installs user trap handler, sets tp, and writes sepc for the given process.
/// Returns the user SATP in a0.
pub fn prepare_user_return() -> usize {
    let (epc, satp) = {
        let mut proc = Process::current().get();
        proc.trapframe().hartid = r_tp();
        (proc.trapframe().epc, proc.pagetable().make_satp())
    };

    intr_off();
    user_trap_handler_install();
    w_sstatus((r_sstatus() & !SSTATUS_SPP) | SSTATUS_SPIE);
    w_sepc(epc);
    satp
}
