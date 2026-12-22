SECTIONS {
    . = 0x200000;
    .text : { *(.entry) *(.text*) }
    .rodata : { *(.rodata*) }
    .data : { *(.data*) }
    /* Reserve zeroed storage before NASM appends the input blocks. */
    .bss : { *(.bss*) }
    .end : { BYTE(0) }
}
