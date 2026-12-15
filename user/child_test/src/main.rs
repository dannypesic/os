#![no_std]
#![no_main]

use shared::{main, println};

main! {
    println!("child: running in userspace");
}
