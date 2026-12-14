#![no_std]

pub mod io;
pub mod mem;
pub mod obj;
pub mod sys;

use core::arch::global_asm;

global_asm!(include_str!("arch/riscv64/start.S"));

#[macro_export]
macro_rules! main {
    ($($body:tt)*) => {
	#[panic_handler]
	fn __user_panic(info: &core::panic::PanicInfo) -> ! {
	    $crate::io::_print(format_args!("User process panicked!"));
	    $crate::io::_print(format_args!("{}", info.message()));
	    unsafe {
		$crate::sys::exit(101);
	    }
	}

	#[allow(unreachable_code)]
	#[unsafe(no_mangle)]
	pub extern "C" fn main() -> i32 {
	    {
		$($body)*
	    };
	    0
	}
    };
}
