My custom OS (inspired by xv6), currently for RISC-V 64, built in Rust. It features a boot sequence, writing to QEMU UART, virtual memory, multi core scheduling + concurrency safety in the kernel, and new filesystem updates.

Install `qemu-system-riscv64` and run with `make qemu`.