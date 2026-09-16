pub mod kalloc;
pub mod virtual_mem;

pub const PAGE_SIZE: usize = 4096;

/// Kernel memory start address.
pub const KERNEL_BASE: usize = 0x80000000;

/// 128MiB of kernel memory.
pub const MEM_END: usize = KERNEL_BASE + 128 * 1024 * 1024;

/// 2^38 addresses. The final SV39 bit is removed to avoid handling sign extension.
pub const MAX_VIRTUAL_ADDRESS: usize = 1 << (9 + 9 + 9 + 12 - 1);

/// The trampoline is always mapped to the highest page before `MAX_VIRTUAL_ADDRESS`.
pub const TRAMPOLINE: usize = MAX_VIRTUAL_ADDRESS - PAGE_SIZE;

/// The trapframe is mapped to the page before the trampoline.
pub const TRAPFRAME: usize = TRAMPOLINE - PAGE_SIZE;

/// The start of the bottom page in the process' stack.
/// The bottom of a process' stack is before the trapframe.
/// This is the highest user accessible page, and the stack grows
/// downwards starting from the final byte of this page.
pub const PROCESS_STACK_BOTTOM: usize = TRAPFRAME - PAGE_SIZE;

unsafe extern "C" {
    /// Provided from `kernel.ld` as the byte at the end of kernel data.
    /// Use `core::ptr::addr_off!(end)` to access address.
    safe static end: u8;

    /// Provided from `kernel.ld` as the byte at the end of kernel text (instructions).
    /// Use `core::ptr::addr_off!(end)` to access address.
    safe static etext: u8;
}
