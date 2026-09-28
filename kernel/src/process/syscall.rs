use crate::memory::kalloc::alloc_page;
use crate::memory::PAGE_SIZE;
use crate::println;
use crate::process::cpu::Cpu;
use crate::process::{context_switch, spawn, Process, ProcessStatus, PROCESS_TABLE};
use shared::sys;

pub fn syscall() {
    // note: interrupts disabled upon calling

    let mut proc = Process::current().get();
    let num = proc.trapframe().a7;
    drop(proc);
    match num {
        sys::SYS_EXIT => {
            proc_exit();
        }
        sys::SYS_PRINTSTR => {
            printstr();
        }
        sys::SYS_SPAWN => {
            user_spawn();
        }
        _ => {
            println!("Unknown syscall: {}", num);
        }
    }
}
/// `shared::sys::SYS_EXIT`
fn proc_exit() {
    unsafe {
        let proc = Process::current().manually_acquire();
        if (*proc).pid == 1 {
            panic!("init attempted to exit!");
        }
        (*proc).process_status = ProcessStatus::Exited((*proc).trapframe().a0);
        println!(
            "{} exiting with code {}",
            (*proc).pid,
            (*proc).trapframe().a0
        );
        context_switch(
            &raw mut (*proc).context,
            &raw const (*Cpu::get_current_cpu()).context,
        );
    }
}

/// `shared::sys::SYS_PRINTSTR`
fn printstr() {
    const STRLEN: usize = 64;

    let mut proc = Process::current().get();
    let user_ptr = proc.trapframe().a0;
    let mut buf: [u8; STRLEN] = [0; STRLEN];
    let len = core::cmp::min(proc.trapframe().a1, STRLEN);
    match proc.pagetable().copy_in(&mut buf[..len], user_ptr) {
        // SAFETY: it's the users fault if this is invalid
        Ok(()) => unsafe {
            println!("{}", core::str::from_utf8_unchecked(&buf[..len]));
        },
        Err(msg) => {
            println!("copy_in failed in syscall: {}", msg);
        }
    }
}

/// `shared::sys::SYS_SPAWN`
fn user_spawn() {
    let mut proc = Process::current().get();
    let img_ptr = proc.trapframe().a0;
    let len = proc.trapframe().a1;
    if len >= PAGE_SIZE {
        proc.trapframe().a0 = 1;
        println!("spawned too long");
        return;
    }
    let pg = alloc_page();
    if pg.is_err() {
        println!("alloc failed");
        proc.trapframe().a0 = 2;
        return;
    }
    let buf = unsafe { &mut (&mut *pg.unwrap())[..len] };

    match proc.pagetable().copy_in(buf, img_ptr) {
        Ok(()) => match spawn(buf) {
            Ok(pi) => {
                println!("user proc spawned a process");
                PROCESS_TABLE[pi].get().process_status = ProcessStatus::Runnable;
                proc.trapframe().a0 = 0;
            }
            Err(_) => {
                println!("spawn failed");
                proc.trapframe().a0 = 3;
            }
        },
        Err(msg) => {
            println!("copy_in failed in syscall: {}", msg);
            proc.trapframe().a0 = 4;
        }
    }
}
