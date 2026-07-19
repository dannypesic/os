use core::cmp::PartialEq;
use core::ptr::{addr_of, write_bytes};
use crate::klib::KResult;
use crate::memory::kalloc::alloc_page;
use crate::memory::{PAGE_SIZE, TRAMPOLINE};
use crate::memory::virtual_mem::{make_satp, map_pages, Pagetable, KERNEL_PAGETABLE, PTE_R, PTE_U, PTE_W, PTE_X};
use crate::process::cpu::Cpu;
use crate::process::ProcessStatus::{Unused, Used};
use crate::process::spinlock::SpinCell;
use crate::trap::usertrap::{prepare_user_return, trampoline, userret};

pub mod spinlock;
pub mod cpu;

pub const NUM_CPU: usize = 3;
pub const NUM_PROC: usize = 64;

#[repr(C)]
pub struct Trapframe {
    /*   0 */ pub kernel_satp: usize,   // kernel page table
    /*   8 */ pub kernel_sp: usize,     // top of process's kernel stack
    /*  16 */ pub trap_handler: usize,   // user_trap()
    /*  24 */ pub epc: usize,           // saved user program counter
    /*  32 */ pub hartid: usize,        // saved kernel tp
    /*  40 */ pub ra: usize,
    /*  48 */ pub sp: usize,
    /*  56 */ pub gp: usize,
    /*  64 */ pub tp: usize,
    /*  72 */ pub t0: usize,
    /*  80 */ pub t1: usize,
    /*  88 */ pub t2: usize,
    /*  96 */ pub s0: usize,
    /* 104 */ pub s1: usize,
    /* 112 */ pub a0: usize,
    /* 120 */ pub a1: usize,
    /* 128 */ pub a2: usize,
    /* 136 */ pub a3: usize,
    /* 144 */ pub a4: usize,
    /* 152 */ pub a5: usize,
    /* 160 */ pub a6: usize,
    /* 168 */ pub a7: usize,
    /* 176 */ pub s2: usize,
    /* 184 */ pub s3: usize,
    /* 192 */ pub s4: usize,
    /* 200 */ pub s5: usize,
    /* 208 */ pub s6: usize,
    /* 216 */ pub s7: usize,
    /* 224 */ pub s8: usize,
    /* 232 */ pub s9: usize,
    /* 240 */ pub s10: usize,
    /* 248 */ pub s11: usize,
    /* 256 */ pub t3: usize,
    /* 264 */ pub t4: usize,
    /* 272 */ pub t5: usize,
    /* 280 */ pub t6: usize,
}

impl Trapframe {

    /// Only called by `process_init()`. `kernel_sp` should be a pointer to the
    /// top of an allocated page for the process' kernel stack, expressed as a `usize`.
    fn new(kernel_sp: usize) -> Trapframe {
        Trapframe {
            kernel_satp: make_satp(*KERNEL_PAGETABLE.get()),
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

#[derive(Clone, Copy, PartialEq)]
pub enum ProcessStatus {
    Unused,
    Used,
    Runnable,
    Running,
    Exited(usize),
}

#[derive(Clone, Copy)]
pub struct Process {
    pub pid: usize,
    pub process_status: ProcessStatus,
    pub trapframe: *mut Trapframe,
    pub pagetable: *mut Pagetable,
}

impl Process {

    const fn empty() -> Process {
        Process {
            pid: 0,
            process_status: Unused,
            trapframe: 0 as *mut Trapframe,
            pagetable: 0 as *mut Pagetable,
        }
    }

    pub fn current() -> *mut Process {
        unsafe { (*Cpu::get_current_cpu()).process }
    }
}

/// The table containing all `Process` structs.
/// New processes are allocated with `alloc_process()`.
static PROCESS_TABLE: SpinCell<[Process; NUM_PROC]> = SpinCell::new([Process::empty(); NUM_PROC]);

/// The counter for the next available PID. Increment after using the value stored.
/// PIDs are not reused. The first value starts at 1 for the init process.
static PID_COUNTER: SpinCell<usize> = SpinCell::new(1);

fn alloc_pid() -> usize {
    let mut pidc = PID_COUNTER.get();
    let pid= *pidc;
    *pidc += 1;
    pid
}

/// The memory allocator and paging must be on. After the process exits,
/// `free_process` must be called to free the `Process` struct.
fn alloc_process() -> KResult<*mut Process> {

    let mut proc_table = PROCESS_TABLE.get();

    for (idx, proc) in proc_table.iter_mut().enumerate() {
        if proc.process_status == Unused {

            // Allocate kernel stack
            let proc_kstack = alloc_page()? as usize;

            // Map to top of kernel memory in between guard pages based on idx
            let kstack_map_addr = TRAMPOLINE - ((3 + 2*idx) * PAGE_SIZE);
            map_pages(*KERNEL_PAGETABLE.get(), kstack_map_addr, proc_kstack, PAGE_SIZE, PTE_R | PTE_W)?;

            // Allocate trapframe
            let trapframe_buf = alloc_page()? as *mut Trapframe;
            unsafe {
                *trapframe_buf = Trapframe::new(proc_kstack + PAGE_SIZE); // set to top of stack
            }

            // Allocate user pagetable
            let pagetable_buf = alloc_page()? as *mut Pagetable;
            unsafe {
                write_bytes(pagetable_buf as *mut u8,0, PAGE_SIZE);
            }

            proc.pid = alloc_pid();
            proc.process_status = Used;
            proc.trapframe = trapframe_buf;
            proc.pagetable = pagetable_buf;

            return Ok(proc as *mut Process);
        }
    }

    Err("Could not find an Unused process in the process table while allocating.")
}

/// Returns to userspace for a given process after it is forked.
fn forkret(process: *mut Process) {

    let userretfn = unsafe { core::mem::transmute::<usize, fn(usize)>(
        TRAMPOLINE + (userret as *const () as usize - trampoline as *const () as usize)
    ) };

    userretfn(prepare_user_return(process))
}

pub fn run_user_proc_test() -> KResult<()> {
    unsafe extern "C" {
        static _initcode_start: u8;
        static _initcode_end: u8;
    }

    let proc = alloc_process()?;
    let proc_text = alloc_page()? as *mut u8;
    let proc_data = alloc_page()? as *mut u8;
    unsafe {
        let start = addr_of!(_initcode_start);
        let len = addr_of!(_initcode_end) as usize - start as usize;
        core::ptr::copy(start, proc_text, len);

        map_pages((*proc).pagetable, 0, proc_text as usize, PAGE_SIZE, PTE_R | PTE_X | PTE_U)?;
        map_pages((*proc).pagetable, PAGE_SIZE, proc_data as usize, PAGE_SIZE, PTE_R | PTE_W | PTE_U)?;
        map_pages((*proc).pagetable, TRAMPOLINE - PAGE_SIZE, (*proc).trapframe as usize, PAGE_SIZE, PTE_R | PTE_W)?;
        map_pages((*proc).pagetable, TRAMPOLINE, trampoline as *const () as usize, PAGE_SIZE, PTE_R | PTE_X)?;


        (*(*proc).trapframe).epc = 0;
        (*(*proc).trapframe).sp = 2 * PAGE_SIZE;
        (*Cpu::get_current_cpu()).process = proc;
    }
    forkret(proc);

    Ok(())
}