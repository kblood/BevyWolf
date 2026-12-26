/* The program lives in the 512 KB of slow memory at $C00000; chip memory is laid out by hand (a500.h). */
SECTIONS
{
    . = 0xc00000;
    .text : { *(.start) *(.text*) }
    .rodata : { *(.rodata*) }
    .data : { *(.data*) }
    . = ALIGN(2);
    __program_end = .;
    .bss (NOLOAD) : { __bss_start = .; *(.bss*) *(COMMON) . = ALIGN(2); __bss_end = .; }
    /* 4 KB of stack below the end of memory */
    ASSERT(__bss_end <= 0xc7f000, "the program does not fit in slow memory")
}
