pub mod kalloc;

pub const PAGE_SIZE: usize = 4096;
pub const KERNEL_BASE: usize = 0x80000000;
pub const MEM_END: usize = KERNEL_BASE + 128 * 1024 * 1024;

unsafe extern "C" {
    /// Provided from `kernel.ld` as the byte at the end of kernel memory.
    /// Use `core::ptr::addr_off!(end)` to access address.
    static end: u8;
}