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
pub fn w_mepc(addr: usize) {
    unsafe {
        asm!(
        "csrw mepc, {}",
        in(reg) addr,
        )
    }
}

#[inline]
pub fn r_satp() -> usize {
    let val: usize;
    unsafe {
        asm!(
        "csrr {}, satp",
        out(reg) val,
        );
    }
    val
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
pub fn w_tp(val: usize) {
    unsafe {
        asm!(
        "mv tp, {}",
        in(reg) val,
        );
    }
}