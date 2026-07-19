.option arch, +m            # enable the M (mul/div) extension for this asm block
.section .text.entry        # kernel.ld places this section first, at 0x8000_0000
.global _entry
_entry:

        la sp, KERNEL_STACK_BASE // defined in start.rs
        li a0, 4096 // kstack size
        csrr a1, mhartid
        addi a1, a1, 1
        mul a0, a0, a1
        add sp, sp, a0

        call    start

        # In case start somehow returns, spin forever instead of reading random memory
spin:
        wfi
        j       spin
