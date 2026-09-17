#![no_std]
#![no_main]

use shared::main;
use shared::sys::printstr;

main! {
    printstr("This message is OFFICIALLY coming from userland!");
}
