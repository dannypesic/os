#![no_std]
#![no_main]

use shared::main;
use shared::printstr;

main! {
    printstr("This message is OFFICIALLY coming from userland!");
}
