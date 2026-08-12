use core::cmp::PartialEq;
use core::ptr::addr_of;
use crate::klib::{Handle, KResult};
use crate::memory::kalloc::{alloc_page};
use crate::memory::{PAGE_SIZE, TRAMPOLINE};
use crate::memory::virtual_mem::{Pagetable, KERNEL_PAGETABLE, PTE_R, PTE_U, PTE_W, PTE_X};
use crate::process::cpu::Cpu;
use crate::process::ProcessStatus::{Unused, Used};
use crate::process::spinlock::SpinCell;
use crate::trap::usertrap::{prepare_user_return, trampoline, userret};

pub mod spinlock;
pub mod cpu;
pub mod syscall;

pub const NUM_CPU: usize = 3;
pub const NUM_PROC: usize = 64;

#[repr(C)]
pub struct Trapframe {
    pub kernel_satp: usize,    // 0        kernel page table
    pub kernel_sp: usize,      // 8        top of process's kernel stack
    pub trap_handler: usize,   // 16       user_trap()
    pub epc: usize,            // 24       saved user program counter
    pub hartid: usize,         // 32       saved kernel tp
    pub ra: usize,             // 40
    pub sp: usize,             // 48
    pub gp: usize,             // 56
    pub tp: usize,             // 64
    pub t0: usize,             // 72
    pub t1: usize,             // 80
    pub t2: usize,             // 88
    pub s0: usize,             // 96
    pub s1: usize,             // 104
    pub a0: usize,             // 112
    pub a1: usize,             // 120
    pub a2: usize,             // 128
    pub a3: usize,             // 136
    pub a4: usize,             // 144
    pub a5: usize,             // 152
    pub a6: usize,             // 160
    pub a7: usize,             // 168
    pub s2: usize,             // 176
    pub s3: usize,             // 184
    pub s4: usize,             // 192
    pub s5: usize,             // 200
    pub s6: usize,             // 208
    pub s7: usize,             // 216
    pub s8: usize,             // 224
    pub s9: usize,             // 232
    pub s10: usize,            // 240
    pub s11: usize,            // 248
    pub t3: usize,             // 256
    pub t4: usize,             // 264
    pub t5: usize,             // 272
    pub t6: usize,             // 280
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
    Exited(usize),
}

pub struct Process {
    pub pid: usize,
    pub process_status: ProcessStatus,
    /// Size of the user address space in bytes (page aligned).
    pub size: usize,
    pub trapframe: Option<Handle<Trapframe>>,
    pub pagetable: Option<Handle<Pagetable>>,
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
            let mut proc = proc_cell.get();
            if proc.process_status == Unused {

                let proc_kstack_start = alloc_page()? as usize;
                // Map to top of kernel memory in between guard pages based on idx
                let kstack_map_addr = TRAMPOLINE - ((3 + 2*idx) * PAGE_SIZE);

                // Note: this will `Err("map_pages: remap")` if the old kernel stack hasn't already been
                // unmapped and freed, which should be called on the destructor that turns a process `Unused`.
                KERNEL_PAGETABLE.get().as_mut().unwrap().map_pages(kstack_map_addr, proc_kstack_start, PAGE_SIZE, PTE_R | PTE_W)?;

                // SAFETY: `proc_kstack_start` is a pointer cast to a usize. The process'
                // kernel stack should be one page, so `proc_kstack_start + PAGE_SIZE` is
                // the address of its top. This page is mapped above, satisfying `Trapframe::new`.
                let trapframe = Handle::new(
                    unsafe {
                        Trapframe::new(kstack_map_addr + PAGE_SIZE)
                    }
                )?;

                // Allocate user pagetable.
                // SAFETY: the pagetable must be fully zeroed: its initialized
                // form is being zeroed.
                let pagetable = unsafe {
                    Handle::<Pagetable>::new_zeroed()?
                };

                proc.pid = Process::alloc_pid();
                proc.process_status = Used;
                proc.size = 0;
                proc.trapframe = Some(trapframe);
                proc.pagetable = Some(pagetable);

                return Ok(
                    idx
                );
            }
        }

        Err("Could not find an Unused process in the process table while allocating.")
    }

    /// Sets the process as `Unused` and performs related cleanups.
    fn free(&mut self) -> KResult<()> {
        // Free the kernel stack in the kernel's pagetable
        Pagetable::unmap_kernel(self.trapframe().kernel_sp - PAGE_SIZE, true)?;

        self.pid = usize::MAX;
        self.size = 0;
        self.process_status = Unused;
        self.trapframe = None;
        self.pagetable = None;
        Ok(())
    }

    const fn empty() -> Process {
        Process {
            pid: usize::MAX,
            process_status: Unused,
            size: 0,
            trapframe: None,
            pagetable: None,
        }
    }

    pub fn current() -> &'static SpinCell<Process> {
        let idx = unsafe {
            (*Cpu::get_current_cpu()).proc_idx.unwrap()
        };
        PROCESS_TABLE.get(idx).unwrap()
    }

}

/// The table containing all `Process` structs.
/// New processes are allocated with `Process::alloc()`
/// and always live in this table.
pub static PROCESS_TABLE: [SpinCell<Process>; NUM_PROC] = [const { SpinCell::new(Process::empty())} ; NUM_PROC];

/// Monotonically increasing counter for PIDs.
/// Begins at 0, so `Process::alloc_pid()` will return 1 for
/// `init`.
static PID_COUNTER: SpinCell<usize> = SpinCell::new(0);

/// Returns to userspace for the current process after it is forked.
fn forkret() {

    let userretfn = unsafe { core::mem::transmute::<usize, fn(usize)>(
        TRAMPOLINE + (userret as *const () as usize - trampoline as *const () as usize)
    ) };

    userretfn(prepare_user_return())
}

pub fn run_user_proc_test() -> KResult<()> {
    unsafe extern "C" {
        static _initcode_start: u8;
        static _initcode_end: u8;
    }

    let idx = Process::alloc()?;
    let mut proc = PROCESS_TABLE[idx].get();
    let proc_text = alloc_page()? as *mut u8;
    let proc_data = alloc_page()? as *mut u8;
    unsafe {
        let start = addr_of!(_initcode_start);
        let len = addr_of!(_initcode_end) as usize - start as usize;
        core::ptr::copy(start, proc_text, len);


        proc.pagetable().map_pages(0, proc_text as usize, PAGE_SIZE, PTE_R | PTE_X | PTE_U)?;
        proc.pagetable().map_pages(PAGE_SIZE, proc_data as usize, PAGE_SIZE, PTE_R | PTE_W | PTE_U)?;
        let trapframe_pa = proc.trapframe() as *mut Trapframe as usize;
        proc.pagetable().map_pages(TRAMPOLINE - PAGE_SIZE, trapframe_pa, PAGE_SIZE, PTE_R | PTE_W)?;
        proc.pagetable().map_pages(TRAMPOLINE, trampoline as *const () as usize, PAGE_SIZE, PTE_R | PTE_X)?;


        proc.trapframe().epc = 0;
        proc.trapframe().sp = 2 * PAGE_SIZE;
        proc.size = 2 * PAGE_SIZE;
        (*Cpu::get_current_cpu()).proc_idx = Some(idx);
    }

    drop(proc);
    forkret();

    Ok(())
}
