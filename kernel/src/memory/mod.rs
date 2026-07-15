pub mod kalloc;
pub mod virtual_mem;

pub const PAGE_SIZE: usize = 4096;

/// Kernel memory start address.
pub const KERNEL_BASE: usize = 0x80000000;

/// 128MiB of kernel memory.
pub const MEM_END: usize = KERNEL_BASE + 128 * 1024 * 1024;

unsafe extern "C" {
    /// Provided from `kernel.ld` as the byte at the end of kernel data.
    /// Use `core::ptr::addr_off!(end)` to access address.
    safe static end: u8;

    /// Provided from `kernel.ld` as the byte at the end of kernel text (instructions).
    /// Use `core::ptr::addr_off!(end)` to access address.
    safe static etext: u8;
}