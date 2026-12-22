/* The comparison harness moves this complete section to a fresh address. */
SECTIONS {
    .text 0 : { KEEP(port.o(.text)) *(.text*) *(.rodata*) }
    .state : { *(.data*) *(.bss*) *(.got*) }
    ASSERT(SIZEOF(.state) == 0, "guest test needs runtime state or absolute addresses")
}
