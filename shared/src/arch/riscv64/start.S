	.section .text
	.globl _start
	.type _start, @function
_start:
	call main
	mv a1, a0
	li a0, 0
	ecall
_safety_loop_start:
	j _safety_loop_start
