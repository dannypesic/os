
use crate::process::cpu::Cpu;
use core::cell::UnsafeCell;
use core::hint;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct Spinlock<T> {
    locked: AtomicBool,
    cpuid: AtomicUsize,
    content: T,
}

impl<T> Spinlock<T> {
    fn acquire(&self) {
        Cpu::push_off();
        if self.cpuid.load(Ordering::Relaxed) == Cpu::get_current_cpuid() {
            panic!(
                "hart {} attempted acquiring its own spinlock!",
                Cpu::get_current_cpuid()
            );
        }
        loop {
            if !self.locked.swap(true, Ordering::Acquire) {
                // breaks when f->t
                break;
            }

            hint::spin_loop();
        }

        self.cpuid
            .store(Cpu::get_current_cpuid(), Ordering::Relaxed);
    }

    fn try_aqcuire(&self) -> Option<()> {
        Cpu::push_off();
        match self.locked.swap(true, Ordering::Acquire) {
            false => {
                self.cpuid
                    .store(Cpu::get_current_cpuid(), Ordering::Relaxed);
                return Some(());
            }
            true => {
                Cpu::pop_off();
                return None;
            }
        }
    }

    fn release(&self) {
        if self.cpuid.load(Ordering::Relaxed) != Cpu::get_current_cpuid() {
            panic!(
                "hart {} attempted releasing hart {}'s spinlock!",
                Cpu::get_current_cpuid(),
                self.cpuid.load(Ordering::Relaxed)
            )
        }
        self.cpuid.store(usize::MAX, Ordering::Relaxed);
        self.locked.store(false, Ordering::Release);
        Cpu::pop_off();
    }

    const fn new(value: T) -> Spinlock<T> {
        Spinlock {
            locked: AtomicBool::new(false),
            cpuid: AtomicUsize::new(usize::MAX),
            content: value,
        }
    }

    unsafe fn force_take(&self) -> *mut T {
        &self.content as *const T as *mut T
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
            SpinGuard { cell: self }
        }
    }

    /// Tries acquiring the lock once, returning `None` if it is already held.
    /// Does not spin. Doesn't panic if a hart tries acquiring its own lock since
    /// no infinite spin occurs.
    pub fn try_get(&self) -> Option<SpinGuard<'_, T>> {
        unsafe {
            match (*self.0.get()).try_aqcuire() {
                Some(_) => return Some(SpinGuard { cell: self }),
                None => {
                    return None;
                }
            }
        }
    }

    /// Manually acquires the spinlock without SpinGuard RAII.
    /// Must be manually released after use.
    pub unsafe fn manually_acquire(&self) -> *mut T {
        let sl = self.0.get();
        unsafe {
            (*sl).acquire();
            &raw mut (*sl).content
        }
    }

    /// Tries manually acquiring the spinlock without SpinGuard RAII.
    /// If the lock is acquired, the function returns a Some, and
    /// the lock must be manually freed after use.
    pub unsafe fn try_manually_acquire(&self) -> Option<*mut T> {
        let sl = self.0.get();
        unsafe {
            match (*sl).try_aqcuire() {
                Some(_) => Some(&raw mut (*sl).content),
                None => {
                    return None;
                }
            }
        }
    }

    /// Manually releases the spinlock given that the current hart
    /// is already holding the lock, bypassing the SpinGuard.
    pub unsafe fn manually_release(&self) {
        unsafe { (*self.0.get()).release() }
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
        unsafe {
            (*self.cell.0.get()).release();
        }
    }
}
