use core::str::from_utf8_unchecked;

use crate::println;
use crate::process::{Process, ProcessStatus};

pub fn syscall() {
    // note: interrupts disabled upon calling

    let mut proc = Process::current().get();

    const STRLEN: usize = 64;
    // syscall num 0 = exit
    //
    // Kernel println! syscall ABI (prints up to STRLEN bytes):
    // Print null-terminated string:
    // a0: syscall num (1)
    // a1: user pointer to cstring
    //
    // Print string with length
    // a0: syscall num (2)
    // a1: user pointer to .ascii string
    // a2: len in bytes
    let num = proc.trapframe().a0;
    if num == 0 {
	if proc.pid == 1 {
	    panic!("init attempted to exit!");
	}
	proc.process_status = ProcessStatus::Exited(proc.trapframe().a1);
	proc.free();
    } else if num == 1 {
	let user_ptr = proc.trapframe().a1;
	let mut buf: [u8; STRLEN] = [0; STRLEN];

	match proc.pagetable().copy_in(&mut buf, user_ptr) {
	    Ok(()) => {
		let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
		unsafe {
		    println!("{}", from_utf8_unchecked(&buf[..len]));
		}
	    },
	    Err(msg) => {
		println!("copy_in failed during syscall: {}", msg);
	    }
	}
	
    } else if num == 2 {
        let user_ptr = proc.trapframe().a1;
	let mut buf: [u8; STRLEN] = [0; STRLEN];
        let len = core::cmp::min(proc.trapframe().a2, 64);
        match proc.pagetable().copy_in(&mut buf[..len], user_ptr) {
            // SAFETY: it's the users fault if this is invalid
            Ok(()) => unsafe {
                println!("{}", core::str::from_utf8_unchecked(&buf[..len]));
            },
            Err(msg) => {
                println!("copy_in failed in syscall: {}", msg);
            }
        }
    } else {
        println!("unknown syscall num {}", num);
    }
}
