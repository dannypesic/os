use core::cell::UnsafeCell;
use crate::arch::riscv::{intr_get, intr_off, intr_on, r_tp};
use crate::process::NUM_CPU;
use crate::process::Process;

#[derive(Clone, Copy)]
pub struct Cpu {
    pub hartid: usize,
    pub intr_off_count: usize,
    prev_intr_enabled: bool,
    pub process: *mut Process,
}

impl Cpu {
    pub fn get_current_cpuid() -> usize {
        r_tp()
    }

    pub fn get_current_cpu() -> *mut Cpu {
        CPUS.get(Self::get_current_cpuid())
    }

    /// Increases interrupt off count for the calling CPU and disables interrupts.
    pub fn push_off() {
        let old = intr_get();
        intr_off();
        let cpu = Self::get_current_cpu();
        unsafe {
            if (*cpu).intr_off_count == 0 {
                (*cpu).prev_intr_enabled = old;
            }
            (*cpu).intr_off_count += 1;
        }
    }

    /// Decreases interrupt off count for the current CPU, and enables interrupts if the value when calling is 1.
    /// Interrupts must be disabled when calling (such as after a `push_off()`).
    pub fn pop_off() {
        if intr_get() { panic!("interrupts enabled during a CPU pop_off()")}
        let cpu = Self::get_current_cpu();
        unsafe {
            if (*cpu).intr_off_count < 1 { panic!("pop_off() occurred without first push_off()") }
            if (*cpu).intr_off_count == 1 && (*cpu).prev_intr_enabled {
                intr_on();
            }
            (*cpu).intr_off_count -= 1;
        }
    }
}

struct Cpus(UnsafeCell<[Cpu; NUM_CPU]>);

// Each hart accesses only its own index, so no aliasing.
unsafe impl Sync for Cpus {}

impl Cpus {
    fn get(&self, i: usize) -> *mut Cpu{
        let base = self.0.get() as *mut Cpu;
        unsafe {base.add(i)}
    }
}

static CPUS: Cpus = Cpus(UnsafeCell::new(
    [Cpu { hartid: 0, intr_off_count: 0, prev_intr_enabled: false, process: 0 as *mut Process }; NUM_CPU]
));