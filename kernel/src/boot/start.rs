use crate::arch::riscv::{
    r_mcounteren, r_menvcfg, r_mhartid, r_mstatus, r_sie, r_time, w_mcounteren, w_medeleg,
    w_menvcfg, w_mepc, w_mideleg, w_mstatus, w_pmpaddr0, w_pmpcfg0, w_satp, w_sie, w_stimecmp,
    w_tp,
};
use crate::boot::TIMER_INTR_RATE;
use crate::memory::PAGE_SIZE;
use crate::process::NUM_CPU;
use core::arch::asm;

#[repr(C, align(4096))]
pub struct KernelStack([u8; PAGE_SIZE]);

#[unsafe(no_mangle)]
pub static mut KERNEL_STACK_BASE: [KernelStack; NUM_CPU] =
    [const { KernelStack([0; PAGE_SIZE]) }; NUM_CPU];

/// Early boot sequence. Grants permissions from `M` to `S` then jumps to `main()`.
#[unsafe(no_mangle)]
pub extern "C" fn start() -> ! {
    let mut mpp: usize = r_mstatus();
    mpp &= !(3 << 11); // clears MPP bits [12:11]
    mpp |= 1 << 11; // sets MPP bits to 01 (supervisor)
    w_mstatus(mpp); // mret jumps to S mode

    let rust_main: unsafe extern "C" fn() -> ! = crate::main;
    w_mepc(rust_main as usize); // mret jumps to main()

    w_satp(0); // disable paging

    // Supervisor Interrupt Enable
    let sie_seie: usize = 1 << 9; // external interrupt enable
    let sie_stie: usize = 1 << 5; // timer interrupt enable

    // delegate all interrupts and exceptions to supervisor mode.
    w_medeleg(0xffff);
    w_mideleg(0xffff);
    w_sie(r_sie() | sie_seie | sie_stie);

    // physical memory protection config: give S all physical memory
    w_pmpaddr0(0x3fffffffffffff);
    w_pmpcfg0(0xf);

    // enable timer interrupts
    w_menvcfg(r_menvcfg() | (1 << 63)); // enable stimecmp
    w_mcounteren(r_mcounteren() | 2); // allow S to use stimecmp and time
    w_stimecmp(r_time() + TIMER_INTR_RATE); // create first timer interrupt

    let id: usize = r_mhartid();
    w_tp(id); // store hart id in tp

    unsafe {
        asm!("mret");
    }

    loop {
        unsafe { asm!("wfi") }; // should never happen
    }
}
