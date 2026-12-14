use crate::arch::riscv::{sfence_vma, w_satp};
use crate::io::uart;
use crate::klib::{Handle, KResult};
use crate::memory::kalloc::{alloc_page, free_page};
use crate::memory::{etext, KERNEL_BASE, MAX_VIRTUAL_ADDRESS, MEM_END, PAGE_SIZE, TRAMPOLINE};
use crate::process::spinlock::SpinCell;
use crate::trap::usertrap::trampoline;
use core::ptr::{addr_of, write_bytes};

/// 10 bits (0), Physical Page Number (44 bits, physical address >> 12), 10 permission bits.
/// - 9: for OS for whatever
/// - 8: for OS for whatever
/// - 7: dirty (set by hardware when a write happens through here)
/// - 6: accessed (set by hardware when any access happens)
/// - 5: global (mapping exists in all address spaces, for ASID stuff so don't worry)
/// - 4: user (accessible to user mode, 0 = only S/M mode)
/// - 3: X
/// - 2: W
/// - 1: R
/// - 0: valid
#[derive(Clone, Copy)]
struct Pte {
    value: usize,
}

impl Pte {
    fn is_valid(&self) -> bool {
        (self.value & 1) != 0
    }

    /// Determines whether the `Pte` points to a real data page.
    fn is_leaf(&self) -> bool {
        (self.value & (PTE_R | PTE_W | PTE_X)) != 0
    }

    fn to_phys_addr(&self) -> usize {
        (self.value >> 10) << 12
    }

    fn as_pagetable(&mut self) -> *mut Pagetable {
        self.to_phys_addr() as *mut Pagetable
    }

    fn phys_addr_to_pte(phys_addr: usize, perms: usize) -> Pte {
        Pte {
            value: ((phys_addr >> 12) << 10) | perms,
        }
    }
}

pub struct Pagetable {
    content: [Pte; 512],
}

impl Pagetable {
    fn get_pte_mut(&mut self, level: i32, virt_addr: usize) -> KResult<*mut Pte> {
        let page_offset = virt_addr >> (12 + level * 9) & 0x1FF;
        match self.content.get_mut(page_offset) {
            None => return Err("Invalid SV39 address"),
            Some(val) => Ok(val as *mut Pte),
        }
    }

    /// Walks the pagetable for a given virtual address, allocating
    /// new pages if `should_alloc` is true. Returns a pointer to
    /// a PTE referring to the final data page.
    fn walk(&mut self, virt_addr: usize, should_alloc: bool) -> KResult<*mut Pte> {
        if virt_addr >= MAX_VIRTUAL_ADDRESS {
            return Err("virtual address above MAX_VIRTUAL_ADDRESS");
        }

        let mut current_pagetable: *mut Pagetable = self;
        for lvl in (1..=2).rev() {
            unsafe {
                let current_pte = (*current_pagetable).get_pte_mut(lvl, virt_addr)?;
                if !(*current_pte).is_valid() {
                    if !should_alloc {
                        return Err(
                            "walk reached an invalid page with no permissions to allocate it",
                        );
                    }
                    let page = alloc_page()?;
                    write_bytes(page as *mut u8, 0, PAGE_SIZE);
                    // note here: this only works because kernel is identity mapped
                    *current_pte = Pte::phys_addr_to_pte(page as usize, PTE_V);
                }
                current_pagetable = (*current_pte).as_pagetable();
            }
        }

        Ok(unsafe { (*current_pagetable).get_pte_mut(0, virt_addr)? })
    }

    /// Creates PTEs for virtual addresses at `virt_addr` that map to physical
    /// addresses starting at `phys_addr` for `size` bytes.
    ///
    /// `virt_addr` and `size` must be page aligned.
    ///
    /// ## Perms
    /// PTE_R: Read
    ///
    /// PTE_W: Write
    ///
    /// PTE_X: Execute
    ///
    /// PTE_U: Accessible from User mode
    pub fn map_pages(
        &mut self,
        virt_addr: usize,
        phys_addr: usize,
        size: usize,
        perms: usize,
    ) -> KResult<()> {
        if virt_addr % PAGE_SIZE != 0 {
            return Err("virt_addr is not page-aligned");
        }
        if size % PAGE_SIZE != 0 {
            return Err("size is not page-aligned");
        }
        if size == 0 {
            return Err("size is 0 bytes");
        }

        let mut init = virt_addr;
        let mut pa = phys_addr;
        let last = virt_addr + size - PAGE_SIZE;

        loop {
            let pte = self.walk(init, true)?;
            unsafe {
                if (*pte).is_valid() {
                    return Err("map_pages: remap");
                }
                *pte = Pte::phys_addr_to_pte(pa, perms | PTE_V);
            }
            if init == last {
                break;
            }
            init += PAGE_SIZE;
            pa += PAGE_SIZE;
        }

        Ok(())
    }

    /// Translate one user page for the requested copy direction.
    fn walk_addr(&mut self, virt_addr: usize, access: usize) -> KResult<usize> {
        let pte = self.walk(virt_addr, false)?;

        unsafe {
            if !(*pte).is_valid() {
                return Err("attempted walk_addr to invalid address");
            }
            let required = PTE_U | access;
            if (*pte).value & required != required {
                return Err("walk_addr: insufficient user page permissions");
            }

            let page_base = (*pte).to_phys_addr();
            Ok(page_base | (virt_addr & (PAGE_SIZE - 1)))
        }
    }

    /// Copies `src.len()` bytes from a kernel slice into user virtual memory
    /// starting at `dst_va` in `self`.
    pub fn copy_out(&mut self, mut dst_va: usize, src: &[u8]) -> KResult<()> {
        let mut copied = 0;
        while copied < src.len() {
            let va_base = dst_va & !(PAGE_SIZE - 1);
            let pa_base = self.walk_addr(va_base, PTE_R | PTE_W)?;

            let offset = dst_va - va_base;
            let n = core::cmp::min(PAGE_SIZE - offset, src.len() - copied);

            unsafe {
                // identity mapped kernel so physical address is a usable pointer.
                let dst = (pa_base + offset) as *mut u8;
                core::ptr::copy_nonoverlapping(src[copied..].as_ptr(), dst, n);
            }

            copied += n;
            dst_va = va_base + PAGE_SIZE;
        }
        Ok(())
    }

    /// Copies `dst.len()` bytes from user virtual memory starting at `src_va`
    /// in `self` into a kernel slice.
    pub fn copy_in(&mut self, dst: &mut [u8], mut src_va: usize) -> KResult<()> {
        let mut copied = 0;
        while copied < dst.len() {
            let va_base = src_va & !(PAGE_SIZE - 1);
            let pa_base = self.walk_addr(va_base, PTE_R)?;

            let offset = src_va - va_base;
            let n = core::cmp::min(PAGE_SIZE - offset, dst.len() - copied);

            unsafe {
                let src = (pa_base + offset) as *const u8;
                core::ptr::copy_nonoverlapping(src, dst[copied..].as_mut_ptr(), n);
            }

            copied += n;
            src_va = va_base + PAGE_SIZE;
        }
        Ok(())
    }

    pub fn make_satp(&self) -> usize {
        (self as *const Pagetable as usize)
            << 20           // erases top 4 bits for mode and 16 for ASID
            >> 32           // shifts bits back by 20, then erases the 12 offset bits, giving Physical Page Number
            | (8 << 60) // top 4 bits must be mode, 8 is mode SV39
    }

    pub fn install_satp(&self) {
        sfence_vma();
        w_satp(self.make_satp());
        sfence_vma()
    }
    /// `Pagetable::unmap` specifically for the kernel pagetable.
    ///
    /// Unmaps the specific page that `virt_addr` is located in.
    /// `should_free` dictates whether the data page is freed to the
    /// kernel memory allocator.
    pub fn unmap_kernel(virt_addr: usize, should_free: bool) -> KResult<()> {
        let mut pt = KERNEL_PAGETABLE.get();
        let pte = pt.as_mut().unwrap().walk(virt_addr, false)?;
        let pa = unsafe { (*pte).to_phys_addr() };
        unsafe {
            (*pte).value = 0;
        }
        sfence_vma();
        if should_free {
            free_page(pa as *mut [u8; PAGE_SIZE])?;
        }
        Ok(())
    }

    /// Unmaps the specific page that `virt_addr` is located in.
    /// `should_free` dictates whether the data page is freed to the
    /// kernel memory allocator.
    pub fn unmap(&mut self, virt_addr: usize, should_free: bool) -> KResult<()> {
        let pte = self.walk(virt_addr, false)?;
        let pa = unsafe { (*pte).to_phys_addr() };
        unsafe {
            (*pte).value = 0;
        }
        if should_free {
            free_page(pa as *mut [u8; PAGE_SIZE])?;
        }
        Ok(())
    }

    fn free_children(&mut self) {
        for pte in &mut self.content {
            // Leaves are skipped: their data pages are owned elsewhere
            if pte.is_valid() && !pte.is_leaf() {
                let child = pte.as_pagetable();
                // Recursion is safe since it's only 3 layers.
                Pagetable::free_children(unsafe { &mut *child });
                let _ = free_page(child as *mut [u8; PAGE_SIZE]);
            }
        }
    }
}

impl Drop for Pagetable {
    /// Frees every interior table below the root; `Handle::drop` frees the root itself.
    fn drop(&mut self) {
        Pagetable::free_children(self);
    }
}

pub const PTE_V: usize = 1;
pub const PTE_R: usize = 1 << 1;
pub const PTE_W: usize = 1 << 2;
pub const PTE_X: usize = 1 << 3;
pub const PTE_U: usize = 1 << 4;

pub static KERNEL_PAGETABLE: SpinCell<Option<Handle<Pagetable>>> = SpinCell::new(None);

fn make_kernel_pagetable() -> KResult<()> {
    let mut pgtbl = KERNEL_PAGETABLE.get();
    let hdl: Handle<Pagetable>;
    // SAFETY: `Pagetable` must be zeroed by default, so a zero-page is valid.
    unsafe {
        hdl = Handle::<Pagetable>::new_zeroed()?;
    }

    *pgtbl = Some(hdl);

    Ok(())
}

fn map_kernel_data() -> KResult<()> {
    let mut pt = KERNEL_PAGETABLE.get();

    let end_text = addr_of!(etext) as usize;

    // UART
    pt.as_mut()
        .unwrap()
        .map_pages(uart::UART0, uart::UART0, PAGE_SIZE, PTE_R | PTE_W)?;

    // Kernel instructions
    pt.as_mut().unwrap().map_pages(
        KERNEL_BASE,
        KERNEL_BASE,
        end_text - KERNEL_BASE,
        PTE_R | PTE_X,
    )?;

    // All kernel data
    pt.as_mut()
        .unwrap()
        .map_pages(end_text, end_text, MEM_END - end_text, PTE_R | PTE_W)?;

    // Trampoline
    pt.as_mut().unwrap().map_pages(
        TRAMPOLINE,
        trampoline as *const () as usize,
        PAGE_SIZE,
        PTE_R | PTE_X,
    )?;

    Ok(())
}

pub fn kvm_init() -> KResult<()> {
    make_kernel_pagetable()?;
    map_kernel_data()?;
    Ok(())
}

pub fn kvm_init_hart() {
    KERNEL_PAGETABLE.get().as_mut().unwrap().install_satp()
}
