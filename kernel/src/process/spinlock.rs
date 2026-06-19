use core::arch::asm;
use crate::process::cpu::Cpu;

pub struct Spinlock {
    locked: u32,
    cpuid: Option<usize>
}

impl Spinlock {
    pub fn acquire(&mut self) {
        Cpu::push_off();
        if !self.cpuid.is_none() {
            if self.cpuid.unwrap() == Cpu::get_current_cpuid() {
                panic!("hart {} attempted acquiring its own spinlock!\nPanicked to prevent kernel deadlock.",
                       self.cpuid.unwrap())
            }
        }
        let mut result: u32;
        loop {
            unsafe {
                asm!(
                "amoswap.w.aq {}, {}, ({})",
                out(reg) result,
                in(reg) 1,
                in(reg) &(self.locked) as *const u32,
                );
            }
            if result == 0 { break; }
        }

        self.cpuid = Some(Cpu::get_current_cpuid());
        self.locked = 1;
    }

    pub fn release(&mut self) {
        if !self.cpuid.is_none() {
            if self.cpuid.unwrap() != Cpu::get_current_cpuid() {
                panic!("hart {} attempted releasing hart {}'s spinlock!",
                       Cpu::get_current_cpuid(),
                       self.cpuid.unwrap()
                )
            }
        }
        unsafe {
            asm!(
            "amoswap.w.rl x0, x0, ({})",
            in(reg)  &(self.locked) as *const u32
            );
        }
        self.cpuid = None;
        self.locked = 0;
        Cpu::pop_off();
    }

    pub const fn new() -> Spinlock {
        Spinlock {
            locked: 0,
            cpuid: None
        }
    }

}

