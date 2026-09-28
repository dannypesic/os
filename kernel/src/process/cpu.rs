use crate::arch::riscv::{intr_get, intr_off, intr_on, r_tp};
use crate::process::{Context, NUM_CPU};
use core::cell::UnsafeCell;

pub struct Cpu {
    pub hartid: usize,
    pub intr_off_count: usize,
    prev_intr_enabled: bool,
    pub proc_idx: Option<usize>,
    pub sched_idx: usize,
    pub context: Context,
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

    /// Decreases interrupt off count for the current CPU, and restores interrupts after the outermost pop.
    /// Interrupts must be disabled when calling (such as after a `push_off()`).
    pub fn pop_off() {
        if intr_get() {
            panic!("interrupts enabled during a CPU pop_off()")
        }
        let cpu = Self::get_current_cpu();
        unsafe {
            if (*cpu).intr_off_count < 1 {
                panic!("pop_off() occurred without first push_off()")
            }
            (*cpu).intr_off_count -= 1;
            if (*cpu).intr_off_count == 0 && (*cpu).prev_intr_enabled {
                intr_on();
            }
        }
    }
}

struct Cpus(UnsafeCell<[Cpu; NUM_CPU]>);

// Each hart accesses only its own index, so no aliasing.
unsafe impl Sync for Cpus {}

impl Cpus {
    fn get(&self, i: usize) -> *mut Cpu {
        let base = self.0.get() as *mut Cpu;
        unsafe { base.add(i) }
    }
}

static CPUS: Cpus = Cpus(UnsafeCell::new(
    [const {
        Cpu {
            hartid: 0,
            intr_off_count: 0,
            prev_intr_enabled: false,
            proc_idx: None,
            sched_idx: 0,
            context: Context::empty(),
        }
    }; NUM_CPU],
));
