#![no_std]
#![no_main]

use shared::main;
use shared::sys::printstr;

main! {
    printstr("I'm a child yo!");
}
