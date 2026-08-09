use crate::memory::virtual_mem::copy_in;
use crate::println;
use crate::process::Process;

pub fn syscall() {
    // note: interrupts disabled upon calling

    let mut proc = Process::current().get();
    // Kernel println! syscall ABI:
    // a0: syscall num (1)
    // a1: user pointer to str
    // a2: len
    let num = proc.trapframe().a0;
    if num == 1 {
        let user_ptr = proc.trapframe().a1;

        // magic num: max length for copied string is 64 because I said so
        let len = core::cmp::min(proc.trapframe().a2, 64);

        let mut buf: [u8; 64] = [0; 64];
        let pt = proc.pagetable() as *mut _;
        match copy_in(pt, &mut buf[..len], user_ptr) {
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