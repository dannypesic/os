#![no_std]
#![no_main]

use shared::{main, println};

main! {
    println!("i'm a child!");
}
