use core::arch::asm;
use crate::arch::riscv::{
    r_mstatus,
    w_mstatus,
    w_mepc,
    w_satp,
    w_pmpaddr0,
    w_pmpcfg0,
    w_medeleg,
    w_mideleg,
    w_sie,
    r_sie,
    r_mhartid,
    w_tp,
};

/// Early boot sequence. Grants permissions from `M` to `S` then jumps to `main()`.
#[no_mangle]
pub extern "C" fn start() -> ! {

    let mut mpp: usize = r_mstatus();
    mpp &= !(3 << 11);      // clears MPP bits [12:11]
    mpp |= 1 << 11;         // sets MPP bits to 01 (supervisor)
    w_mstatus(mpp);         // mret jumps to S mode

    let rust_main: unsafe extern "C" fn() -> ! = crate::main;
    w_mepc(rust_main as usize);     // mret jumps to main()

    w_satp(0);      // disable paging

    // Supervisor Interrupt Enable
    let sie_seie: usize = 1 << 9;       // external interrupt enable
    let sie_stie: usize = 1 << 5;       // timer interrupt enable

    // delegate all interrupts and exceptions to supervisor mode.
    w_medeleg(0xffff);
    w_mideleg(0xffff);
    w_sie(r_sie() | sie_seie | sie_stie);

    // physical memory protection config: give S all physical memory
    w_pmpaddr0(0x3fffffffffffff);
    w_pmpcfg0(0xf);

    // LATER: ask for timer interrupts

    let id: usize = r_mhartid();
    w_tp(id);       // store hart id in tp

    unsafe { asm!("mret"); }

    loop {
        unsafe { asm!("wfi") }; // should never happen
    }
}