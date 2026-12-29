| Where AmigaDOS enters the program, and the parts the system calls: the vertical blank and the input handler.

    .section .start,"ax"
    .globl  start
start:
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    move.l  %a0,%a2                         | the command line
    move.l  %d0,%d2
    move.l  4.w,%a6
    move.l  %a6,SysBase
    move.l  %sp,system_stack
    lea     stack_top,%sp
    sub.l   %a1,%a1
    jsr     -294(%a6)                       | FindTask(0)
    move.l  %d0,%a3
    sub.l   %a4,%a4                         | the Workbench's message, if it started us
    tst.l   172(%a3)                        | pr_CLI
    bne.s   1f
    lea     92(%a3),%a0                     | pr_MsgPort
    jsr     -384(%a6)                       | WaitPort
    lea     92(%a3),%a0
    jsr     -372(%a6)                       | GetMsg
    move.l  %d0,%a4
    moveq   #0,%d2
1:  move.l  %a4,workbench
    move.l  %d2,-(%sp)
    move.l  %a2,-(%sp)
    jsr     main
.Lleave:
    move.l  %d0,%d7
    move.l  system_stack,%sp
    move.l  workbench,%a4
    move.l  %a4,%d0
    beq.s   2f
    move.l  4.w,%a6
    jsr     -132(%a6)                       | Forbid: the Workbench must not unload us before we are gone
    move.l  %a4,%a1
    jsr     -378(%a6)                       | ReplyMsg
2:  move.l  %d7,%d0
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    rts

    .text

| leave(return code): out of the program from wherever it is.
    .globl  leave
leave:
    move.l  4(%sp),%d0
    jmp     .Lleave

| The vertical blank: a1 holds is_Data; d0-d1, a0-a1 are free, and Z set lets the next server run.
    .globl  vblank_server
vblank_server:
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    jsr     on_vblank
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    lea     0xdff000,%a0
    moveq   #0,%d0
    rts

| The input handler: a0 the events. Raw keys are noted in keys[] and every event is swallowed.
    .globl  input_handler
input_handler:
    move.l  %a0,%d1
1:  tst.l   %d1
    beq.s   3f
    move.l  %d1,%a0
    cmp.b   #1,4(%a0)                       | IECLASS_RAWKEY
    bne.s   2f
    move.w  6(%a0),%d0
    cmp.w   #0x100,%d0
    bcc.s   2f
    move.w  %d0,%d1
    and.w   #0x7f,%d1
    lea     keys,%a1
    btst    #7,%d0
    seq     %d0
    and.b   #1,%d0
    move.b  %d0,(%a1,%d1.w)
    beq.s   2f
    lea     pressed,%a1
    move.b  #1,(%a1,%d1.w)
2:  move.l  (%a0),%d1
    bra.s   1b
3:  moveq   #0,%d0
    rts

    .bss
    .balign 4
    .globl  SysBase
SysBase:        .skip 4
system_stack:   .skip 4
                .globl workbench
workbench:      .skip 4
                .skip 16384
stack_top:
