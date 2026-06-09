.section .text.entry        # kernel.ld places this section first, at 0x8000_0000
.global _entry
_entry:
        la      sp, _stack_top   # _stack_top is defined by kernel.ld
        call    start

        # In case start somehow returns, spin forever instead of reading random memory
spin:
        wfi
        j       spin
