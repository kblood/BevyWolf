/* One hunk of code and data and one of zeroes; build.py makes the hunk file from the relocations the linker keeps. */
SECTIONS
{
    . = 0;
    .text : { *(.start) *(.text*) *(.rodata*) *(.data*) . = ALIGN(4); }
    .bss . (NOLOAD) : { *(.bss*) *(COMMON) . = ALIGN(4); }
}
