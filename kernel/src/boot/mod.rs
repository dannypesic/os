mod start;

/// Number of timer ticks before an interrupt. QEMU timer clock
/// is 10 MHz.
pub const TIMER_INTR_RATE: usize = 5000000;
