/* The program's first words, at the start of slow memory where the loader jumps, and the converted game data. */

    .section .start,"ax"
    .globl start
start:
    lea     0xc80000,%sp
    lea     __bss_start,%a0
    lea     __bss_end,%a1
1:  cmp.l   %a1,%a0
    bcc.s   2f
    clr.w   (%a0)+
    bra.s   1b
2:  jsr     main
    bra.s   2b

    .section .rodata
    .even
    .globl gamedata
gamedata:
    .incbin "data.bin"
    .even
