use crate::syscall;

/// todo lf docs
pub const SYS_EXIT: usize = 0;

/// todo lf docs
pub const SYS_PRINTSTR: usize = 1;

/// Spawns a new process from a file image in memory.
/// Uses the image pointer and the size in bytes.
pub const SYS_SPAWN: usize = 2;

/// Prints a string to UART.
pub fn printstr(msg: &str) {
    unsafe {
        let _ = syscall!(
            SYS_PRINTSTR,
            msg.as_bytes().as_ptr() as usize,
            msg.as_bytes().len()
        );
    }
}

/// Exits the process using the given exit code.
pub fn exit(code: usize) -> ! {
    unsafe {
        let _ = syscall!(SYS_EXIT, code);
    }
    loop {} //precaution
}

/// Spanws a process from the file image in memory.
pub fn spawn_mem(img: &[u8]) {
    unsafe {
        let _ = syscall!(SYS_SPAWN, img.as_ptr() as usize, img.len());
    }
}

/// Triggers a system call with the given syscall number and any arguments.
/// Returns a `usize` with the value that some syscalls may create. Safety
/// is determined per syscall by the caller.
#[macro_export]
macro_rules! syscall {
    ($num:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, lateout("a0") ret);
	    ret
	}
    };

    ($num:expr, $a0:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, in("a0") $a0, lateout("a0") ret);
	    ret
	}
    };

    ($num:expr, $a0:expr, $a1:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, in("a0") $a0, in("a1") $a1, lateout("a0") ret);
	    ret
	}
    };

    ($num:expr, $a0:expr, $a1:expr, $a2:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, in("a0") $a0, in("a1") $a1, in("a2") $a2, lateout("a0") ret);
	    ret
	}
    };

    ($num:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, in("a0") $a0, in("a1") $a1, in("a2") $a2, in("a3") $a3, lateout("a0") ret);
	    ret
	}
    };

    ($num:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, in("a0") $a0, in("a1") $a1, in("a2") $a2, in("a3") $a3, in("a4") $a4, lateout("a0") ret);
	    ret
	}
    };

    ($num:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, in("a0") $a0, in("a1") $a1, in("a2") $a2, in("a3") $a3, in("a4") $a4, in("a5") $a5, lateout("a0") ret);
	    ret
	}
    };

    ($num:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {
	{
	    let ret: usize;
	    core::arch::asm!("ecall", in("a7") $num, in("a0") $a0, in("a1") $a1, in("a2") $a2, in("a3") $a3, in("a4") $a4, in("a5") $a5, in("a6") $a6, lateout("a0") ret);
	    ret
	}
    };
}
