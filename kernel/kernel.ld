OUTPUT_ARCH("riscv")
ENTRY(_entry)          /* execution starts in entry.S */

SECTIONS
{
  /* Drop DWARF unwind tables to keep instructions clean. */
  /DISCARD/ : { *(.eh_frame) *(.eh_frame_hdr) }

  . = 0x80000000;      /* QEMU boots kernel into this address, so immediately start executing instructions. */

  /* Ensures that instructions are placed at the very beginning where QEMU starts reading. */
  .text : {
    *(.text.entry)
    *(.text .text.*)
    *(inittext)
    . = ALIGN(0x1000);
    _trampoline = .;
    *(trampsec)
    . = ALIGN(0x1000);
    ASSERT(. - _trampoline == 0x1000, "error: trampoline larger than one page");
    PROVIDE(etext = .);
  }

  . = ALIGN(0x1000);
  .rodata : {
    *(.srodata .srodata.*)
    *(.rodata .rodata.*)
  }

  . = ALIGN(0x1000);
  .data : {
    *(.sdata .sdata.*)
    *(.data .data.*)
  }

  .bss : {
    *(.sbss .sbss.*)
    *(.bss .bss.*)
  }

  PROVIDE(end = .);
}
