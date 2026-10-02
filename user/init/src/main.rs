#![no_std]
#![no_main]

use shared::mem::AlignedBuffer;
use shared::sys::{reap_proc, spawn_mem};
use shared::{main, println};

main! {
    println!("this is coming from userland init");
    static CHILD_IMG: AlignedBuffer<{include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/child_test").len()}> = AlignedBuffer(*include_bytes!("../../../target/riscv64gc-unknown-none-elf/release/child_test"));
    match spawn_mem(CHILD_IMG.as_slice()) {
    Ok(()) => { reap_proc(); }
    Err(msg) => { panic!("{}", msg); }
    }
    loop {};
}
