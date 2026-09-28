#![no_std]
#![no_main]

use shared::main;
use shared::mem::AlignedBuffer;
use shared::sys::{printstr, spawn_mem};

main! {
    printstr("This message is OFFICIALLY coming from userland!");
    static CHILD_IMG: AlignedBuffer<{include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/child_test").len()}> = AlignedBuffer(*include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/child_test"));
    spawn_mem(CHILD_IMG.as_slice());
    loop {}
}
