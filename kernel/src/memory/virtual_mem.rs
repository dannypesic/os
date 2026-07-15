use core::ptr::{addr_of, write_bytes};
use crate::arch::riscv::{sfence_vma, w_satp};
use crate::io::uart;
use crate::klib::KResult;
use crate::memory::kalloc::alloc_page;
use crate::memory::{etext, KERNEL_BASE, MEM_END, PAGE_SIZE};
use crate::process::spinlock::SpinCell;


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
    value: usize
}

impl Pte {
    fn is_valid(&self) -> bool {
        (self.value & 1) != 0
    }

    fn get_pagetable_mut(&self) -> *mut Pagetable {
        ((self.value >> 10) << 12) as *mut Pagetable
    }

    fn phys_addr_to_pte(phys_addr: usize, perms: usize) -> Pte {
        Pte { value: ((phys_addr >> 12) << 10) | perms }
    }

}

struct Pagetable {
     content: [Pte; 512]
}

impl Pagetable {

    fn get_pte_mut(&mut self, level: i32, virt_addr: usize) -> KResult<*mut Pte> {
        let page_offset = virt_addr >> (12 + level * 9) & 0x1FF;
        match self.content.get_mut(page_offset) {
            None => { return Err("Invalid SV39 address") },
            Some(val) => { Ok(val as *mut Pte) }
        }
    }
}

/// 2^38 addresses. The final SV39 bit is removed to avoid handling sign extension.
const MAX_VIRTUAL_ADDRESS: usize = 1 << (9 + 9 + 9 + 12 - 1);
const PTE_VALID: usize = 1;

/// Walks the pagetable for a given virtual address, allocating
/// new pages if `should_alloc` is true. Returns a pointer to
/// a PTE referring to the final data page.
fn walk(pagetable: *mut Pagetable, virt_addr: usize, should_alloc: bool) -> KResult<*mut Pte> {
    if virt_addr >= MAX_VIRTUAL_ADDRESS { return Err("virtual address above MAX_VIRTUAL_ADDRESS") }

    let mut current_pagetable = pagetable;
    for lvl in (1..=2).rev() {
        unsafe {
            let current_pte = (*current_pagetable).get_pte_mut(lvl, virt_addr)?;
            if !(*current_pte).is_valid() {
                if !should_alloc { return Err("walk reached an invalid page with no permissions to allocate it"); }
                let page = alloc_page()?;
                write_bytes(page as *mut u8, 0, PAGE_SIZE);
                // note here: this only works because kernel is identity mapped
                *current_pte = Pte::phys_addr_to_pte(page as usize, PTE_VALID);
            }
            current_pagetable = (*current_pte).get_pagetable_mut();
        }
    }

    Ok(unsafe { (*current_pagetable).get_pte_mut(0, virt_addr)? })
}

/// Creates PTEs for virtual addresses at `virt_addr` that map to physical
/// addresses starting at `phys_addr` for `size` bytes.
///
/// `virt_addr` and `size` must be page aligned.
fn map_pages(pagetable: *mut Pagetable, virt_addr: usize, phys_addr: usize, size: usize, perms: usize) -> KResult<()> {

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
        let pte = walk(pagetable, init, true)?;
        unsafe {
            if (*pte).is_valid() {
                return Err("map_pages: remap");
            }
            *pte = Pte::phys_addr_to_pte(pa, perms | PTE_VALID );
        }
        if init == last { break; }
        init += PAGE_SIZE;
        pa += PAGE_SIZE;
    }

    Ok(())
}

fn install_satp(pagetable: &Pagetable) {
    sfence_vma();

    let satp = ((pagetable as *const Pagetable) as usize)
        << 20           // erases top 4 bits for mode and 16 for ASID
        >> 32           // shifts bits back by 20, then erases the 12 offset bits, giving Physical Page Number
        | (8 << 60)     // top 4 bits must be mode, 8 is mode SV39
    ;
    w_satp(satp);
    sfence_vma()
}

static KERNEL_PAGETABLE: SpinCell<*mut Pagetable> = SpinCell::new(0 as *mut Pagetable);

fn make_kernel_pagetable() {
    let mut pgtbl = KERNEL_PAGETABLE.get();
    match alloc_page() {
        Err(msg) => { panic!("{}", msg) },
        Ok(page) => {
            unsafe { write_bytes(page as *mut u8, 0, PAGE_SIZE); }
            *pgtbl = page as *mut Pagetable;
        }
    }
}

fn map_kernel_data() -> KResult<()> {
    const R: usize = 1 << 1;
    const W: usize = 1 << 2;
    const X: usize = 1 << 3;
    let pt = *KERNEL_PAGETABLE.get();

    // My IDE is flagging this even though it is perfectly safe.
    // If you are running into the same issue, ignore it.
    let end_text = addr_of!(etext) as usize;

    // UART
    map_pages(pt, uart::UART0, uart::UART0, PAGE_SIZE, R | W)?;

    // Kernel instructions
    map_pages(pt, KERNEL_BASE, KERNEL_BASE, end_text - KERNEL_BASE, R | X)?;

    // All kernel data
    map_pages(pt, end_text, end_text, MEM_END - end_text, R | W)?;

    // Later: map trampoline

    Ok(())
}

pub fn kvm_init() {
    make_kernel_pagetable();
    map_kernel_data().expect("failed to initially memmap kernel pages");
}

pub fn kvm_init_hart() {
    unsafe { install_satp(&**KERNEL_PAGETABLE.get()) }
}