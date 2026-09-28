#![no_std]

pub mod sys;
pub mod mem;

use core::arch::{global_asm};

global_asm!(include_str!("arch/riscv64/start.S"));

#[macro_export]
macro_rules! main {
    ($($body:tt)*) => {
	#[panic_handler]
	fn __user_panic(info: &core::panic::PanicInfo) -> ! {
	    unsafe {
		$crate::sys::exit(101);
	    }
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
