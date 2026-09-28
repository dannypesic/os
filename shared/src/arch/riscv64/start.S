	.section .text
	.globl _start
	.type _start, @function
_start:
	call main
	li a7, 0
	li a0, 0
	ecall
_safety_loop_start:
	j _safety_loop_start
