use crate::klib::{FromBytes, Handle, KResult};
use crate::memory::kalloc::{alloc_page, free_page};
use crate::memory::virtual_mem::{Pagetable, KERNEL_PAGETABLE, PTE_R, PTE_U, PTE_W, PTE_X};
use crate::memory::{PAGE_SIZE, PROCESS_STACK_BOTTOM, TRAMPOLINE, TRAPFRAME};
use crate::process::cpu::Cpu;
use crate::process::elf::{ElfHeader, ElfProgramHeader};
use crate::process::spinlock::SpinCell;
use crate::process::ProcessStatus::{Unused, Used};
use crate::trap::usertrap::{prepare_user_return, trampoline, userret};
use core::cmp::PartialEq;
use core::ptr::write_bytes;
use shared::mem::AlignedBuffer;

pub mod cpu;
pub mod elf;
pub mod scheduler;
pub mod spinlock;
pub mod syscall;

pub const NUM_CPU: usize = 3;
pub const NUM_PROC: usize = 64;

#[repr(C)]
#[derive(Clone)]
pub struct Context {
    pub ra: usize,  // 0
    pub sp: usize,  // 8
    pub s0: usize,  // 16
    pub s1: usize,  // 24
    pub s2: usize,  // 32
    pub s3: usize,  // 40
    pub s4: usize,  // 48
    pub s5: usize,  // 56
    pub s6: usize,  // 64
    pub s7: usize,  // 72
    pub s8: usize,  // 80
    pub s9: usize,  // 88
    pub s10: usize, // 96
    pub s11: usize, // 104
}

unsafe extern "C" {
    pub unsafe fn context_switch(old: *mut Context, new: *const Context);
}

impl Context {
    const fn empty() -> Context {
        Context {
            ra: 0,
            sp: 0,
            s0: 0,
            s1: 0,
            s2: 0,
            s3: 0,
            s4: 0,
            s5: 0,
            s6: 0,
            s7: 0,
            s8: 0,
            s9: 0,
            s10: 0,
            s11: 0,
        }
    }
}

#[repr(C)]
pub struct Trapframe {
    pub kernel_satp: usize,  // 0        kernel page table
    pub kernel_sp: usize,    // 8        top of process's kernel stack
    pub trap_handler: usize, // 16       user_trap()
    pub epc: usize,          // 24       saved user program counter
    pub hartid: usize,       // 32       saved kernel tp
    pub ra: usize,           // 40
    pub sp: usize,           // 48
    pub gp: usize,           // 56
    pub tp: usize,           // 64
    pub t0: usize,           // 72
    pub t1: usize,           // 80
    pub t2: usize,           // 88
    pub s0: usize,           // 96
    pub s1: usize,           // 104
    pub a0: usize,           // 112
    pub a1: usize,           // 120
    pub a2: usize,           // 128
    pub a3: usize,           // 136
    pub a4: usize,           // 144
    pub a5: usize,           // 152
    pub a6: usize,           // 160
    pub a7: usize,           // 168
    pub s2: usize,           // 176
    pub s3: usize,           // 184
    pub s4: usize,           // 192
    pub s5: usize,           // 200
    pub s6: usize,           // 208
    pub s7: usize,           // 216
    pub s8: usize,           // 224
    pub s9: usize,           // 232
    pub s10: usize,          // 240
    pub s11: usize,          // 248
    pub t3: usize,           // 256
    pub t4: usize,           // 264
    pub t5: usize,           // 272
    pub t6: usize,           // 280
}

impl Trapframe {
    /// Does *not* allocate the process' kernel stack.
    /// # Safety
    /// - `kernel_sp` must be a pointer cast to a `usize`.
    /// - It must point to the top of a process' kernel stack,
    ///   which must be pre-allocated and mapped in the kernel pagetable.
    unsafe fn new(kernel_sp: usize) -> Trapframe {
        Trapframe {
            kernel_satp: KERNEL_PAGETABLE.get().as_ref().unwrap().make_satp(),
            kernel_sp,
            trap_handler: crate::trap::usertrap::user_trap as *const () as usize,
            epc: 0,
            hartid: 0,
            ra: 0,
            sp: 0,
            gp: 0,
            tp: 0,
            t0: 0,
            t1: 0,
            t2: 0,
            s0: 0,
            s1: 0,
            a0: 0,
            a1: 0,
            a2: 0,
            a3: 0,
            a4: 0,
            a5: 0,
            a6: 0,
            a7: 0,
            s2: 0,
            s3: 0,
            s4: 0,
            s5: 0,
            s6: 0,
            s7: 0,
            s8: 0,
            s9: 0,
            s10: 0,
            s11: 0,
            t3: 0,
            t4: 0,
            t5: 0,
            t6: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProcessStatus {
    Unused,
    Used,
    Runnable,
    Running,
    WaitingPacket,
    Exited(usize),
}

pub struct Process {
    pub pid: usize,
    pub process_status: ProcessStatus,
    /// Size of the user address space in bytes (page aligned). Does not include stack.
    pub size: usize,
    /// Size of the user stack in bytes (page aligned).
    pub stack_size: usize,
    pub trapframe: Option<Handle<Trapframe>>,
    pub pagetable: Option<Handle<Pagetable>>,
    pub context: Context,
    /// PID of its parent
    pub parent: usize,
    pub objects: crate::obj::syscall::Handles,
}

impl Process {
    pub fn trapframe(&mut self) -> &mut Trapframe {
        self.trapframe.as_mut().expect("process has no trapframe")
    }
    pub fn pagetable(&mut self) -> &mut Pagetable {
        self.pagetable.as_mut().expect("process has no pagetable")
    }

    /// Fetches the next PID.
    fn alloc_pid() -> usize {
        let mut val = PID_COUNTER.get();
        *val += 1;
        *val
    }

    /// Allocates a new process within the process table.
    /// Returns the index of the process within the table.
    ///
    /// The memory allocator and paging must be enabled.
    fn alloc() -> KResult<usize> {
        for (idx, proc_cell) in PROCESS_TABLE.iter().enumerate() {
            match proc_cell.try_get() {
                None => {
                    continue;
                }
                Some(mut proc) => {
                    if proc.process_status == Unused {
                        let proc_kstack_start = alloc_page()? as usize;
                        // Map to top of kernel memory in between guard pages based on idx
                        let kstack_map_addr = TRAMPOLINE - ((3 + 2 * idx) * PAGE_SIZE);

                        // Note: this will `Err("map_pages: remap")` if the old kernel stack hasn't already been
                        // unmapped and freed, which should be called on the destructor that turns a process `Unused`.
                        KERNEL_PAGETABLE.get().as_mut().unwrap().map_pages(
                            kstack_map_addr,
                            proc_kstack_start,
                            PAGE_SIZE,
                            PTE_R | PTE_W,
                        )?;

                        // SAFETY: `proc_kstack_start` is a pointer cast to a usize. The process'
                        // kernel stack should be one page, so `proc_kstack_start + PAGE_SIZE` is
                        // the address of its top. This page is mapped above, satisfying `Trapframe::new`.
                        let trapframe =
                            Handle::new(unsafe { Trapframe::new(kstack_map_addr + PAGE_SIZE) })?;

                        proc.context.sp = kstack_map_addr + PAGE_SIZE;
                        proc.context.ra = user_return as *const () as usize;

                        // Allocate user pagetable.
                        // SAFETY: the pagetable must be fully zeroed: its initialized
                        // form is being zeroed.
                        let pagetable = unsafe { Handle::<Pagetable>::new_zeroed()? };

                        proc.pid = Process::alloc_pid();
                        proc.process_status = Used;
                        proc.size = 0;
                        proc.trapframe = Some(trapframe);
                        proc.pagetable = Some(pagetable);

                        return Ok(idx);
                    }
                }
            }
        }

        Err("Could not find an Unused process in the process table while allocating.")
    }

    /// Sets the process as `Unused` and performs related cleanups.
    fn free(&mut self) {
        // Free the kernel stack in the kernel's pagetable
        let _ = Pagetable::unmap_kernel(self.trapframe().kernel_sp - PAGE_SIZE, true);

        let size = self.size;

        // unmap & free each data page
        // note that an elf can put data wherever, not just in a block, so use
        // operating system specific pte val for freeing later todo
        let num_pages = size / PAGE_SIZE;
        for pg in 0..num_pages {
            let _ = self.pagetable().unmap(pg * PAGE_SIZE, true);
        }

        // unmap & free each stack page
        let stack_top = PROCESS_STACK_BOTTOM + PAGE_SIZE - self.stack_size;
        for pg in 0..(self.stack_size / PAGE_SIZE) {
            let _ = self.pagetable().unmap(stack_top + pg * PAGE_SIZE, true);
        }

        self.pid = usize::MAX;
        self.size = 0;
        self.stack_size = 0;
        self.process_status = Unused;
        self.trapframe = None;
        self.pagetable = None;
    }

    const fn empty() -> Process {
        Process {
            pid: usize::MAX,
            process_status: Unused,
            size: 0,
            stack_size: 0,
            trapframe: None,
            pagetable: None,
            context: Context::empty(),
            parent: 1,
            objects: crate::obj::syscall::Handles::new(),
        }
    }

    pub fn current() -> &'static SpinCell<Process> {
        let idx = unsafe { (*Cpu::get_current_cpu()).proc_idx.unwrap() };
        PROCESS_TABLE.get(idx).unwrap()
    }
}

/// The table containing all `Process` structs.
/// New processes are allocated with `Process::alloc()`
/// and always live in this table.
pub static PROCESS_TABLE: [SpinCell<Process>; NUM_PROC] =
    [const { SpinCell::new(Process::empty()) }; NUM_PROC];

/// Monotonically increasing counter for PIDs.
/// Begins at 0, so `Process::alloc_pid()` will return 1 for
/// `init`.
static PID_COUNTER: SpinCell<usize> = SpinCell::new(0);

/// Returns to userspace for the current process on the CPU.
/// Its lock in the process table must be manually acquired.
pub fn user_return() -> ! {
    let idx = unsafe { (*Cpu::get_current_cpu()).proc_idx.unwrap() };

    unsafe {
        PROCESS_TABLE[idx].manually_release();
    }
    let userretfn = unsafe {
        core::mem::transmute::<usize, fn(usize) -> !>(
            TRAMPOLINE + (userret as *const () as usize - trampoline as *const () as usize),
        )
    };

    userretfn(prepare_user_return())
}

/// Spawns a process given a byte buffer representing an ELF.
/// Returns the process' index in the process table.
pub fn spawn(img: &[u8]) -> KResult<usize> {
    spawn_from_image(img.len(), |offset, dst| {
        let end = offset
            .checked_add(dst.len())
            .ok_or("spawn: image offset overflow")?;
        let src = img.get(offset..end).ok_or("spawn: image read past end")?;
        dst.copy_from_slice(src);
        Ok(())
    })
}

/// Spawns a process from an ELF image whose bytes can be read by file offset.
/// The reader must fill the entire destination slice on success.
pub fn spawn_from_image(
    img_len: usize,
    mut read_at: impl FnMut(usize, &mut [u8]) -> KResult<()>,
) -> KResult<usize> {
    let idx = Process::alloc()?;
    match elf_to_proc(img_len, &mut read_at, idx) {
        Ok(_) => return Ok(idx),
        Err(msg) => {
            let mut proc = PROCESS_TABLE[idx].get();
            proc.free();
            return Err(msg);
        }
    }
}

fn read_image_at(
    img_len: usize,
    read_at: &mut impl FnMut(usize, &mut [u8]) -> KResult<()>,
    offset: usize,
    dst: &mut [u8],
) -> KResult<()> {
    let end = offset
        .checked_add(dst.len())
        .ok_or("spawn: image offset overflow")?;
    if end > img_len {
        return Err("spawn: image read past end");
    }
    read_at(offset, dst)
}

fn elf_to_proc(
    img_len: usize,
    read_at: &mut impl FnMut(usize, &mut [u8]) -> KResult<()>,
    proc_idx: usize,
) -> KResult<()> {
    let mut hdr_buf = AlignedBuffer::<{ size_of::<ElfHeader>() }>::new_zeroed();
    read_image_at(img_len, read_at, 0, hdr_buf.as_mut())?;
    let hdr = ElfHeader::from_bytes(hdr_buf.as_slice())?;
    hdr.valid()?;
    if hdr.phentsize as usize != size_of::<ElfProgramHeader>() {
        return Err("spawn elf: invalid program header size");
    }

    let mut proc = PROCESS_TABLE[proc_idx].get();

    // allocate and map segments (tracking proc size)
    for ph_idx in 0..hdr.phnum as usize {
        let ph_offset = hdr
            .phoff
            .checked_add(
                ph_idx
                    .checked_mul(size_of::<ElfProgramHeader>())
                    .ok_or("spawn elf: ph overflow")?,
            )
            .ok_or("spawn elf: ph overflow")?;
        let mut ph_buf = AlignedBuffer::<{ size_of::<ElfProgramHeader>() }>::new_zeroed();
        read_image_at(img_len, read_at, ph_offset, ph_buf.as_mut())?;
        let eph = ElfProgramHeader::from_bytes(ph_buf.as_slice())?;
        if eph.kind != 1 {
            continue;
        }
        if eph.mem_size == 0 {
            continue;
        }
        if eph.file_size > eph.mem_size {
            return Err("spawn: segment's file cannot fit in requested memory");
        }

        let v_page_addr = (eph.virt_addr / PAGE_SIZE) * PAGE_SIZE; // integer divide rounds down
        let mut v_page_off = eph.virt_addr % PAGE_SIZE;
        let num_pages: usize = (v_page_off
            .checked_add(eph.mem_size)
            .ok_or("spawn elf: overflow")?)
        .div_ceil(PAGE_SIZE);
        let mut bytes_needed = eph.file_size;
        let mut file_bytes_copied: usize = 0;

        for i in 0..num_pages {
            let count = (PAGE_SIZE - v_page_off).min(bytes_needed);

            let dp = alloc_page()?;
            unsafe {
                write_bytes(dp as *mut u8, 0, PAGE_SIZE);
            }

            let checked_va = v_page_addr
                .checked_add(i.checked_mul(PAGE_SIZE).ok_or("spawn elf: va_overflow")?)
                .ok_or("spawn elf: va overflow")?;
            let mp =
                proc.pagetable()
                    .map_pages(checked_va, dp as usize, PAGE_SIZE, eph.get_perms(true));
            if mp.is_err() {
                free_page(dp)?;
                return mp;
            }
            // todo: this will memory leak if not all pages are continuous.
            // a better system should be implemented to track all pages that a process owns (honestly just ptr+sz per segment is probably fine)
            proc.size += PAGE_SIZE;

            if count > 0 {
                let off = eph
                    .offset
                    .checked_add(file_bytes_copied)
                    .ok_or("spawn elf: overflow")?;
                let page = unsafe { &mut *dp };
                read_image_at(
                    img_len,
                    read_at,
                    off,
                    &mut page[v_page_off..v_page_off + count],
                )?;
                file_bytes_copied += count;
                bytes_needed -= count;
            }

            // offset only applied to the first page
            if i == 0 {
                v_page_off = 0;
            }
        }
    }

    // allocate and map stack (tracking stack size)
    for i in 0..1 {
        // 1 pg
        let dp = alloc_page()?;
        match proc.pagetable().map_pages(
            PROCESS_STACK_BOTTOM - i * PAGE_SIZE,
            dp as usize,
            PAGE_SIZE,
            PTE_R | PTE_W | PTE_U,
        ) {
            Err(msg) => {
                free_page(dp)?;
                return Err(msg);
            }
            Ok(_) => {}
        }
        proc.stack_size += PAGE_SIZE;
    }

    // map trapframe
    let trapframe_pa = proc.trapframe() as *mut Trapframe as usize;
    proc.pagetable()
        .map_pages(TRAPFRAME, trapframe_pa, PAGE_SIZE, PTE_R | PTE_W)?;

    // map trampoline
    proc.pagetable().map_pages(
        TRAMPOLINE,
        trampoline as *const () as usize,
        PAGE_SIZE,
        PTE_R | PTE_X,
    )?;

    proc.trapframe().epc = hdr.entry;
    proc.trapframe().sp = PROCESS_STACK_BOTTOM + PAGE_SIZE; // bottom of user stack

    Ok(())
}

/// Runs a process based on its index in the process table. // todo delete
pub fn run_proc(idx: usize) -> ! {
    let mut proc = PROCESS_TABLE[idx].get();
    proc.process_status = ProcessStatus::Running;
    drop(proc);
    unsafe {
        (*Cpu::get_current_cpu()).proc_idx = Some(idx);
        user_return()
    }
}
