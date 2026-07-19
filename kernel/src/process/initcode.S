.section inittext
.globl _initcode_start
.globl _initcode_end
_initcode_start:
     li a0, 1
     li a2, 3
     addi sp, sp, -16
     mv a1, sp
     li t0, 104
     li t1, 105
     li t2, 105
     sb t0, 0(sp)
     sb t1, 1(sp)
     sb t2, 2(sp)
     ecall
usrspin:
    j usrspin
_initcode_end: