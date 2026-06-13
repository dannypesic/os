.section .text
.globl kernelvec
.align 2
kernelvec:
        # make room to save registers.
        addi sp, sp, -256

        # since s registers are callee saved, kerneltrap() ensures they're not clobbered
        sd ra, 0(sp)
        # sp: save not needed
        sd gp, 16(sp)
        # tp (hartid) not saved in case we moved cpus
        sd t0, 32(sp)
        sd t1, 40(sp)
        sd t2, 48(sp)
        sd a0, 72(sp)
        sd a1, 80(sp)
        sd a2, 88(sp)
        sd a3, 96(sp)
        sd a4, 104(sp)
        sd a5, 112(sp)
        sd a6, 120(sp)
        sd a7, 128(sp)
        sd t3, 216(sp)
        sd t4, 224(sp)
        sd t5, 232(sp)
        sd t6, 240(sp)

        # Rust trap handler
        call kerneltrap

        ld ra, 0(sp)
        # sp: save not needed
        ld gp, 16(sp)
        # tp (hartid) not saved in case we moved cpus
        ld t0, 32(sp)
        ld t1, 40(sp)
        ld t2, 48(sp)
        ld a0, 72(sp)
        ld a1, 80(sp)
        ld a2, 88(sp)
        ld a3, 96(sp)
        ld a4, 104(sp)
        ld a5, 112(sp)
        ld a6, 120(sp)
        ld a7, 128(sp)
        ld t3, 216(sp)
        ld t4, 224(sp)
        ld t5, 232(sp)
        ld t6, 240(sp)

        addi sp, sp, 256
        sret