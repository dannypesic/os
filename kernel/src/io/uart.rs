//! A minimal driver for the QEMU `virt` machine's 16550A UART (serial port).

use crate::process::spinlock::SpinCell;
use core::fmt;

pub struct Uart;

pub static UART: SpinCell<Uart> = SpinCell::new(Uart);

pub const UART0: usize = 0x1000_0000;

const THR: usize = 0; // Transmit Holding Register: write a byte here to send it
const LSR: usize = 5; // Line Status Register: tells us when the UART is ready
const LSR_TX_IDLE: u8 = 1 << 5; // LSR bit 5: transmit holding register is empty

/// Pointer to UART register at `offset`.
fn reg(offset: usize) -> *mut u8 {
    (UART0 + offset) as *mut u8
}

impl Uart {
    fn putchar(&self, c: u8) {
        unsafe {
            // Wait for the previous byte to drain so we don't overwrite it.
            while core::ptr::read_volatile(reg(LSR)) & LSR_TX_IDLE == 0 {}
            core::ptr::write_volatile(reg(THR), c);
        }
    }

    pub fn write_bytes(&self, bytes: &[u8]) {
        for &byte in bytes {
            self.putchar(byte);
        }
    }
}

impl fmt::Write for Uart {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.write_bytes(s.as_bytes());
        Ok(())
    }
}
