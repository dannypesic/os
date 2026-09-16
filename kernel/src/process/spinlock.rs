    use core::arch::asm;
    use core::cell::UnsafeCell;
    use core::ops::{Deref, DerefMut};
    use crate::process::cpu::Cpu;


    struct Spinlock<T> {
        locked: u32,
        cpuid: isize,
        content: T
    }

    impl<T> Spinlock<T> {
        pub fn acquire(&mut self) {
            Cpu::push_off();
            if self.cpuid == Cpu::get_current_cpuid() as isize {
                panic!("hart {} attempted acquiring its own spinlock!", Cpu::get_current_cpuid());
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

            self.cpuid = Cpu::get_current_cpuid() as isize;
        }

        pub fn release(&mut self) {
            if self.cpuid != Cpu::get_current_cpuid() as isize {
                panic!("hart {} attempted releasing hart {}'s spinlock!",
                       Cpu::get_current_cpuid(),
                       self.cpuid
                )
            }
            self.cpuid = -1;
            unsafe {
                asm!(
                "amoswap.w.rl x0, x0, ({})",
                in(reg)  &(self.locked) as *const u32
                );
            }
            Cpu::pop_off();
        }

        pub const fn new(value: T) -> Spinlock<T> {
            Spinlock {
                locked: 0,
                cpuid: -1,
                content: value,
            }
	}
	
	unsafe fn force_take(&mut self) -> &mut T {
	    self.locked = 1;
	    &mut self.content
        }
    }

    /// Safe wrapper over `Spinlock`, allowing several threads to
    /// atomically access and modify static data.
    pub struct SpinCell<T>(UnsafeCell<Spinlock<T>>);

    unsafe impl<T> Sync for SpinCell<T> {}

    pub struct SpinGuard<'a, T> {
        cell: &'a SpinCell<T>,
    }


    impl<T> SpinCell<T> {

        pub const fn new(value: T) -> SpinCell<T> {
            SpinCell(UnsafeCell::new(Spinlock::new(value)))
        }

        /// Gets the value inside the `SpinCell` where the resulting `SpinGuard` can be
        /// dereferenced into the lock's contents. If a different hart calls `get()` while
        /// it is already held, the thread spins until the holding hart's `SpinGuard` is
        /// dropped or goes out of scope.
        pub fn get(&self) -> SpinGuard<'_, T> {
           unsafe {
               (*self.0.get()).acquire();
               SpinGuard {cell: self}
           }
        }
	/// Forcibly takes the spinlock in violate of concurrency safety. Only for use during panic.
	pub unsafe fn force_take(&self) -> *mut T {
	    (*self.0.get()).force_take()
	}

    }

    impl<T> Deref for SpinGuard<'_, T> {
        type Target = T;
        fn deref(&self) -> &T {
            unsafe { &(*self.cell.0.get()).content }
        }
    }

    impl<T> DerefMut for SpinGuard<'_, T> {
        fn deref_mut(&mut self) -> &mut T {
            unsafe { &mut (*self.cell.0.get()).content }
        }
    }

    impl<T> Drop for SpinGuard<'_, T> {
        fn drop(&mut self) {
            unsafe { (*self.cell.0.get()).release(); }
        }
    }



