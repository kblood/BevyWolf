/* The 32-bit multiply and divide that the compiler calls for, which the 68000 has no instruction for. */

    .text
    .globl __mulsi3
__mulsi3:
    move.w  4(%sp),%d0
    mulu.w  10(%sp),%d0
    move.w  6(%sp),%d1
    mulu.w  8(%sp),%d1
    add.w   %d1,%d0
    swap    %d0
    clr.w   %d0
    move.w  6(%sp),%d1
    mulu.w  10(%sp),%d1
    add.l   %d1,%d0
    rts

| d0 / d1, unsigned: quotient in d0, remainder in d1
udivmod:
    move.l  %d2,-(%sp)
    move.l  %d3,-(%sp)
    moveq   #0,%d2
    moveq   #31,%d3
1:  add.l   %d0,%d0
    addx.l  %d2,%d2
    cmp.l   %d1,%d2
    bcs.s   2f
    sub.l   %d1,%d2
    addq.l  #1,%d0
2:  dbra    %d3,1b
    move.l  %d2,%d1
    move.l  (%sp)+,%d3
    move.l  (%sp)+,%d2
    rts

    .globl __udivsi3
__udivsi3:
    move.l  4(%sp),%d0
    move.l  8(%sp),%d1
    bra.s   udivmod

    .globl __umodsi3
__umodsi3:
    move.l  4(%sp),%d0
    move.l  8(%sp),%d1
    bsr.s   udivmod
    move.l  %d1,%d0
    rts

    .globl __divsi3
__divsi3:
    move.l  %d4,-(%sp)
    moveq   #0,%d4
    move.l  8(%sp),%d0
    bpl.s   1f
    neg.l   %d0
    not.w   %d4
1:  move.l  12(%sp),%d1
    bpl.s   2f
    neg.l   %d1
    not.w   %d4
2:  bsr.s   udivmod
    tst.w   %d4
    beq.s   3f
    neg.l   %d0
3:  move.l  (%sp)+,%d4
    rts
