use crate::memory::virtual_mem::walk_addr;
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
        // note: this is very unoptimized because i dont want to create the copyin yet (lazy :D ) todo

        let user_ptr = proc.trapframe().a1;

        // magic num: max length for copied string is 64
        let len = proc.trapframe().a2;

        let mut buf: [u8; 64] = [0; 64];
        let mut idx: usize = 0;
        loop {
            if idx >= len || idx == 64 { break; } // so we print whatever can fit in if it overflows
            match walk_addr(proc.pagetable(), user_ptr + idx) {
                Ok(val) => {
                    unsafe {
                        buf[idx] = *(val as *const u8);
                    }
                }
                Err(msg) => {
                    println!("{}", msg);
                    println!("message from syscall until walk error:");
                    break;
                }
            }
            idx += 1;
        }
        // SAFETY: it's the users fault if this breaks
        unsafe {
            println!("{}", core::str::from_utf8_unchecked(&buf[..idx]));
        }
    } else {
        println!("unknown syscall num {}", num);
    }
}