use core::arch::asm;

#[inline]
pub fn r_mstatus() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "csrr {}, mstatus",
        out(reg) val,
        );
    }
    val
}

#[inline]
pub fn w_mstatus(val: usize) {
    unsafe {
        asm!(
        "csrw mstatus, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_sstatus() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "csrr {}, sstatus",
        out(reg) val,
        );
    }
    val
}

#[inline]
pub fn w_sstatus(val: usize) {
    unsafe {
        asm!(
        "csrw sstatus, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_sepc() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "csrr {}, sepc",
        out(reg) val,
        );
    }
    val
}

#[inline]
pub fn w_sepc(val: usize) {
    unsafe {
        asm!(
        "csrw sepc, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_scause() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "csrr {}, scause",
        out(reg) val,
        );
    }
    val
}

#[inline]
pub fn w_mepc(addr: usize) {
    unsafe {
        asm!(
        "csrw mepc, {}",
        in(reg) addr,
        )
    }
}

#[inline]
pub fn w_satp(pt_addr: usize) {
    unsafe {
        asm!(
        "csrw satp, {}",
        in(reg) pt_addr,
        );
    }
}

#[inline]
pub fn sfence_vma() {
    unsafe {
        asm!("sfence.vma zero, zero");
    }
}


#[inline]
pub fn w_pmpaddr0(addr: usize) {
    unsafe {
        asm!(
        "csrw pmpaddr0, {}",
        in(reg) addr,
        );
    }
}

#[inline]
pub fn w_pmpcfg0(val: usize) {
    unsafe {
        asm!(
        "csrw pmpcfg0, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn w_medeleg(val: usize) {
    unsafe {
        asm!(
        "csrw medeleg, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn w_mideleg(val: usize) {
    unsafe {
        asm!(
        "csrw mideleg, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_sie() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "csrr {}, sie",
        out(reg) val,
        );
    }
    val
}

#[inline]
pub fn w_sie(val: usize) {
    unsafe {
        asm!(
        "csrw sie, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_mhartid() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "csrr {}, mhartid",
        out(reg) val,
        );
    }
    val
}

#[inline]
pub fn r_tp() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "mv {}, tp",
        out(reg) val,
        );
    }
    val
}

#[inline]
pub fn w_tp(val: usize) {
    unsafe {
        asm!(
        "mv tp, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_menvcfg() -> usize {
    let x: usize;
    unsafe {
        asm!(
        "csrr {}, menvcfg",
        out(reg) x,
        );
    }
    x
}

#[inline]
pub fn w_menvcfg(val: usize) {
    unsafe {
        asm!(
        "csrw menvcfg, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_mcounteren() -> usize {
    let x: usize;
    unsafe {
        asm!(
        "csrr {}, mcounteren",
        out(reg) x,
        );
    }
    x
}
#[inline]
pub fn w_mcounteren(val: usize) {
    unsafe {
        asm!(
        "csrw mcounteren, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn w_stimecmp(val: usize) {
    unsafe {
        asm!(
        "csrw stimecmp, {}",
        in(reg) val,
        );
    }
}

#[inline]
pub fn r_time() -> usize {
    let x: usize;
    unsafe {
        asm!(
        "csrr {}, time",
        out(reg) x,
        );
    }
    x
}

#[inline]
pub fn w_stvec(val: usize) {
    unsafe {
        asm!(
        "csrw stvec, {}",
        in(reg) val,
        );
    }
}

const SSTATUS_SIE: usize = 1 << 1; // Supervisor Interrupt Enable
#[inline]
pub fn intr_get() -> bool {
    let x: usize = r_sstatus();
     (x & SSTATUS_SIE) != 0
}


/// Enabled interrupts.
/// 
/// # Safety
/// Must not be called while a lock is held in the given hart.
/// This could cause a deadlock, so ensure that all `SpinGuard`s
/// are dropped before calling.
#[inline]
pub unsafe fn intr_on() {
    w_sstatus(r_sstatus() | SSTATUS_SIE);
}

#[inline]
pub fn intr_off() {
    w_sstatus(r_sstatus() & !SSTATUS_SIE);
}
