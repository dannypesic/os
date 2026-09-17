use crate::println;
use crate::process::{Process, ProcessStatus};
use shared::sys;

pub fn syscall() {
    // note: interrupts disabled upon calling
    
    let mut proc = Process::current().get();
    let num = proc.trapframe().a7;
    drop(proc);
    match num {
	sys::SYS_EXIT => {
	    proc_exit();
	},
	sys::SYS_PRINTSTR => {
	    printstr();
	},
	_ => {
	    println!("Unknown syscall: {}", num);
	}
	
    }
}
/// `shared::sys::SYS_EXIT`
fn proc_exit() {
    let mut proc = Process::current().get();
    if proc.pid == 1 {
	panic!("init attempted to exit!");
    }
    proc.process_status = ProcessStatus::Exited(proc.trapframe().a1);
    proc.free();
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
