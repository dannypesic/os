//! A minimal driver for the QEMU `virt` machine's 16550A UART (serial port).

use core::cell::UnsafeCell;
use core::fmt;
use crate::process::spinlock::Spinlock;

/// Wrapper for UART I/O. Use `UartWriter` to write over UART.
pub struct Uart { pub lock: UnsafeCell<Spinlock> }

static UART: Uart = Uart {lock: UnsafeCell::new(Spinlock::new()) };


const UART0: usize = 0x1000_0000;

const THR: usize = 0; // Transmit Holding Register: write a byte here to send i22t
const LSR: usize = 5; // Line Status Register: tells us when the UART is ready
const LSR_TX_IDLE: u8 = 1 << 5; // LSR bit 5: transmit holding register is empty

/// Pointer to UART register at `offset`.
fn reg(offset: usize) -> *mut u8 {
    (UART0 + offset) as *mut u8
}

impl Uart {
    fn get_lock(&self) -> *mut Spinlock {
        self.lock.get()
    }

    fn putchar(&self, c: u8) {
        unsafe {
            // Wait for the previous byte to drain so we don't overwrite it.
            while core::ptr::read_volatile(reg(LSR)) & LSR_TX_IDLE == 0 {}
            core::ptr::write_volatile(reg(THR), c);
        }
    }
    fn write_str(&self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            self.putchar(b);
        }
        Ok(())
    }
}

// Safe because Uart is a Spinlock wrapper, so interior mutability is permissible
unsafe impl Sync for Uart {}

/// API for writing over UART.
pub struct UartWriter;

impl UartWriter {
    pub fn acquire() {
        unsafe { (*UART.get_lock()).acquire() }
    }
    pub fn release() {
        unsafe { (*UART.get_lock()).release() }
    }
}
impl fmt::Write for UartWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        UART.write_str(s)
    }
}