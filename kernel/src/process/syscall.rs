use crate::println;
use crate::process::cpu::Cpu;
use crate::process::{context_switch, spawn_from_image, Process, ProcessStatus, PROCESS_TABLE};
use shared::sys;

pub fn syscall() {
    // note: interrupts disabled upon calling

    let mut proc = Process::current().get();
    let num = proc.trapframe().a7;
    drop(proc);
    match num {
        sys::SYS_OBJ_OPEN..=sys::SYS_DAEMON_REPLY => crate::obj::syscall::run(),
        sys::SYS_EXIT => {
            proc_exit();
        }
        sys::SYS_PRINTSTR => {
            printstr();
        }
        sys::SYS_SPAWN => {
            user_spawn();
        }
        sys::SYS_REAP => {
            reap();
        }
        _ => {
            println!("Unknown syscall: {}", num);
        }
    }
}
/// `shared::sys::SYS_EXIT`
fn proc_exit() {
    unsafe {
        let proc_cell = Process::current();
        let proc = proc_cell.manually_acquire();
        if (*proc).pid == 1 {
            panic!("init attempted to exit!");
        }

        let proc_idx = (*Cpu::get_current_cpu()).proc_idx.unwrap();
        let pid = (*proc).pid;

        // prevents deadlock
        proc_cell.manually_release();

        crate::obj::packet::disconnect(pid);
        crate::obj::syscall::close_all();

        for (idx, child_cell) in PROCESS_TABLE.iter().enumerate() {
            if idx == proc_idx {
                continue;
            }

            let mut child = child_cell.get();
            if child.process_status != ProcessStatus::Unused && child.parent == pid {
                child.parent = 1;
            }
        }

        let proc = proc_cell.manually_acquire();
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

    let mut read_failed = false;
    let result = spawn_from_image(len, |offset, dst| {
        let src_va = img_ptr.checked_add(offset).ok_or_else(|| {
            read_failed = true;
            "spawn: user image address overflow"
        })?;
        let read = proc.pagetable().copy_in(dst, src_va);
        if read.is_err() {
            read_failed = true;
        }
        read
    });

    match result {
        Ok(pi) => {
            println!("user proc spawned a process");
            {
                let mut p = PROCESS_TABLE[pi].get();
                p.parent = proc.pid;
                p.process_status = ProcessStatus::Runnable;
            }
            proc.trapframe().a0 = 0;
        }
        Err(msg) => {
            println!("spawn failed: {}", msg);
            proc.trapframe().a0 = if read_failed { 4 } else { 3 };
        }
    }
}

/// `shared::sys::SYS_REAP`
fn reap() {
    let mut parent_proc = Process::current().get();

    for proc in PROCESS_TABLE.iter() {
        match proc.try_get() {
            None => {}
            Some(mut p) => {
                if p.parent == parent_proc.pid {
                    if let ProcessStatus::Exited(ret) = p.process_status {
                        let dst_va = parent_proc.trapframe().a0;
                        match parent_proc.pagetable().copy_out(dst_va, &ret.to_ne_bytes()) {
                            Ok(_) => {
                                parent_proc.trapframe().a0 = 0;
                                println!("reaped pid {}", p.pid);
                                p.free();
                                return;
                            }
                            Err(_) => {
                                parent_proc.trapframe().a0 = 1;
                                return;
                            }
                        }
                    }
                }
            }
        }
    }
    parent_proc.trapframe().a0 = 1;
}
