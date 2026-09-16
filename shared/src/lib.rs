#![no_std]

use core::arch::{asm, global_asm};

global_asm!(include_str!("arch/riscv64/start.S"));

#[macro_export]
macro_rules! main {
    ($($body:tt)*) => {
	#[panic_handler]
	fn __user_panic(info: &core::panic::PanicInfo) -> ! {
	    unsafe {
		core::arch::asm!(
		    "ecall",
		    in("a0") 0usize,
		    in("a1") 101usize,
		);
	    }
	    loop {}
	}
	
	#[unsafe(no_mangle)]
	pub extern "C" fn main() -> i32 {
	    {
		$($body)*
	    };
	    0
	}
    };
}

/// Prints a string (represen to UART.
pub fn printstr(msg: &str) {
    let s = msg.as_bytes();
    unsafe {
	asm!(
	    "ecall",
	    in("a0") 2usize,
	    in("a1") s.as_ptr(),
	    in("a2") s.len(),
	);
    }
}
