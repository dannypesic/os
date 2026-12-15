use crate::syscall;

/// todo lf docs
pub const SYS_EXIT: usize = 0;

/// Write up to PRINT_CHUNK bytes from userspace without appending a newline.
pub const SYS_PRINTSTR: usize = 1;
pub const PRINT_CHUNK: usize = 64;

/// Spawns a new process from a file image in memory.
/// Uses the image pointer and the size in bytes.
pub const SYS_SPAWN: usize = 2;

/// Frees an exited child process. Accepts a usize-pointer to the
/// exit code in a0. Returns the success value (0 = success, 1 = failure)
/// in a0.
///
/// Note that this system call may fail even if a zombie process
/// exists in the process table. The callee must ensure that
/// 0 is received for each child process.
pub const SYS_REAP: usize = 3;

/// Prints a string to UART.
pub fn printstr(msg: &str) {
    for chunk in msg.as_bytes().chunks(PRINT_CHUNK) {
        unsafe {
            let _ = syscall!(SYS_PRINTSTR, chunk.as_ptr() as usize, chunk.len());
        }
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
pub fn spawn_mem(img: &[u8]) -> Result<(), &'static str> {
    let val;
    unsafe {
        val = syscall!(SYS_SPAWN, img.as_ptr() as usize, img.len());
    }
    match val {
        0 => {
            return Ok(());
        }
        1 => {
            return Err("spawn_mem: image too large");
        }
        2 => {
            return Err("spawn_mem: system: memory allocation failed");
        }
        3 => {
            return Err("spawn_mem: process couldn't spawn");
        }
        4 => {
            return Err("spawn_mem: couldn't copy_in user memory");
        }
        _ => {
            panic!("spawn_mem: unknown error")
        }
    }
}

/// Loops until reaping 1 child process, returning its exit code.
pub fn reap_proc() -> usize {
    let mut ret = usize::MAX;
    loop {
        let success = unsafe { syscall!(SYS_REAP, &mut ret) };

        if success == 0 {
            return ret;
        }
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

pub const SYS_OBJ_OPEN: usize = 4;
pub const SYS_OBJ_CLOSE: usize = 5;
pub const SYS_OBJ_CALL: usize = 6;

// Buffered call: handle, op, &args[5], input, input_len, output, capacity.
// Register: path, path_len, &type_id, major. Receive: &header, input, capacity.
// Reply: request_id, status, value, output, length. All return (status, value).
pub const SYS_OBJ_CALL_BUFFERED: usize = 7;
pub const SYS_DAEMON_REGISTER: usize = 8;
pub const SYS_DAEMON_RECEIVE: usize = 9;
pub const SYS_DAEMON_REPLY: usize = 10;
