use crate::memory::{end, MEM_END, PAGE_SIZE};
use crate::process::spinlock::{SpinCell};
use crate::klib::KResult;

#[derive(Clone)]
struct RunPage {
    next: *mut RunPage
}

struct KernelMemory {
    next: *mut RunPage,
    free_pages: usize
}

static KERNEL_MEMORY: SpinCell<KernelMemory> = SpinCell::new(
    KernelMemory {
        next: 0 as *mut RunPage,
        free_pages: 0
    }
);

pub fn init_mem_pages() {
    unsafe {
        let mut page_ptr: *mut u8 = core::ptr::addr_of!(end) as *mut u8;

        // round up to nearest page
        if (page_ptr as usize) % PAGE_SIZE != 0 {
            page_ptr = page_ptr.add(PAGE_SIZE - ((page_ptr as usize) % PAGE_SIZE));
        }

        loop {
            if (page_ptr as usize) <= (MEM_END - PAGE_SIZE) {
                free_page(page_ptr as *mut [u8; PAGE_SIZE]).unwrap();
                page_ptr = page_ptr.add(PAGE_SIZE);
            } else {
                break;
            }
        }
    }
}

/// Frees a page obtained from `alloc_page()`, returning it to the kernel. 
/// Fails if `page` is not page aligned, beyond max memory address, or
/// inside of kernel data.
pub fn free_page(page: *mut [u8; PAGE_SIZE]) -> KResult<()>{
    let addr = page as *const u8;
    unsafe {
        if (
            addr as usize % PAGE_SIZE != 0) ||
            (addr < core::ptr::addr_of!(end) ||
                addr as usize >= MEM_END
            ) {
            return Err("invalid page address used for free_page()");
        }

        let mut kernel_mem = KERNEL_MEMORY.get();

        let r = addr as *mut RunPage;
        (*r).next = kernel_mem.next;
        kernel_mem.next = r;
        kernel_mem.free_pages += 1;
    }
    Ok(())
}

/// Allocates a 4096 byte memory page.
/// `free_page()` must be called when done to prevent a memory leak.
/// The returning address is a kernel virtual address.
/// 
/// The returned pointer is guaranteed to be non-null.
pub fn alloc_page() -> KResult<*mut [u8; PAGE_SIZE]>{
    unsafe {
        let mut kernel_mem = KERNEL_MEMORY.get();
        let ret = kernel_mem.next.clone();
        if ret == (0 as *mut RunPage) {
            return Err("kernel out of memory");
        }
        kernel_mem.next = (*kernel_mem.next).next;
        kernel_mem.free_pages -= 1;
        Ok(ret as *mut [u8; PAGE_SIZE])
    } // todo make this return NonNull
}

pub fn get_free_pages() -> usize {
    KERNEL_MEMORY.get().free_pages
}