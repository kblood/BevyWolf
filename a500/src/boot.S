| The boot block. It reads the packed program through trackdisk.device, takes the machine, and unpacks the program
| to slow memory and the pictures and sounds to chip memory. PACKED (bytes on disk from the third sector) is
| given by the build.

.equ STAGE, 0x8000          | the packed bytes wait here while they are unpacked
.equ SAFE, 0x7f800          | where the unpacker runs from
.equ CHUNK, 5632            | a track

    .text
    .globl block
block:
    .ascii  "DOS"
    .byte   0
    .long   0               | checksum, set by the build
    .long   880

| a1: trackdisk's request, a6: exec
    move.l  %a1,%a2
    move.l  #ROUNDED,%d0
    moveq   #0,%d1
    jsr     -198(%a6)       | AllocMem
    tst.l   %d0
    beq     fail
    move.l  %d0,%a3
    move.l  #CHUNK,%d0
    moveq   #2,%d1          | chip
    jsr     -198(%a6)
    tst.l   %d0
    beq     fail
    move.l  %d0,%a4

    move.l  #1024,%d5
    move.l  #ROUNDED,%d6
    move.l  %a3,%a5
read:
    move.w  #2,28(%a2)      | read
    move.l  #CHUNK,36(%a2)
    move.l  %a4,40(%a2)
    move.l  %d5,44(%a2)
    move.l  %a2,%a1
    jsr     -456(%a6)       | DoIO
    tst.b   31(%a2)
    bne     fail
    move.l  %a4,%a0
    move.w  #CHUNK/4-1,%d0
1:  move.l  (%a0)+,(%a5)+
    dbra    %d0,1b
    add.l   #CHUNK,%d5
    sub.l   #CHUNK,%d6
    bgt     read

    move.w  #9,28(%a2)      | motor off
    clr.l   36(%a2)
    move.l  %a2,%a1
    jsr     -456(%a6)

    lea     super(%pc),%a5
    jsr     -30(%a6)        | Supervisor

fail:
    move.w  #0x0f00,0xdff180
    bra.s   fail

super:
    move.w  #0x2700,%sr
    lea     0xdff000,%a6
    move.w  #0x7fff,0x9a(%a6)
    move.w  #0x7fff,0x9c(%a6)
    move.w  #0x7fff,0x96(%a6)
    move.w  #0x0000,0x180(%a6)
    lea     away(%pc),%a0
    lea     SAFE,%a1
    move.w  #(away_end-away)/2-1,%d0
1:  move.w  (%a0)+,(%a1)+
    dbra    %d0,1b
    lea     SAFE,%sp
    jmp     SAFE

| ---- runs at SAFE ----
away:
    lea     0xc00000,%a0    | the slow memory has to be there, all 512 KB of it
    move.w  #0x1234,(%a0)
    move.w  #0x5678,0xc7fffe
    cmp.w   #0x1234,(%a0)
    bne     noslow
    cmp.w   #0x5678,0xc7fffe
    bne     noslow

    move.l  %a3,%a0
    lea     STAGE,%a1
    move.l  #ROUNDED/4,%d0
    cmp.l   %a1,%a0
    bcs.s   2f
1:  move.l  (%a0)+,(%a1)+
    subq.l  #1,%d0
    bne.s   1b
    bra.s   unpack
2:  move.l  #ROUNDED,%d1
    add.l   %d1,%a0
    add.l   %d1,%a1
3:  move.l  -(%a0),-(%a1)
    subq.l  #1,%d0
    bne.s   3b

unpack:
    lea     STAGE,%a0
    move.l  (%a0)+,%d4
    lea     (%a0,%d4.l),%a2
    lea     0xc00000,%a1
    bsr.s   depack
    move.l  %a0,%d4
    addq.l  #1,%d4
    bclr    #0,%d4
    move.l  %d4,%a0
    move.l  (%a0)+,%d4
    lea     (%a0,%d4.l),%a2
    lea     0x50000,%a1
    bsr.s   depack
    jmp     0xc00000

noslow:
    move.w  #0x0f0f,0xdff180
    bra.s   noslow

| an LZ4 block from a0 up to a2, to a1
depack:
    moveq   #0,%d0
    move.b  (%a0)+,%d0      | the token
    move.l  %d0,%d1
    lsr.w   #4,%d1          | literals
    cmp.w   #15,%d1
    bne.s   2f
1:  moveq   #0,%d2
    move.b  (%a0)+,%d2
    add.l   %d2,%d1
    cmp.b   #255,%d2
    beq.s   1b
2:  tst.l   %d1
    beq.s   4f
3:  move.b  (%a0)+,(%a1)+
    subq.l  #1,%d1
    bne.s   3b
4:  cmp.l   %a2,%a0
    bcc.s   9f
    moveq   #0,%d3
    move.b  1(%a0),%d3      | the offset, low byte first
    lsl.w   #8,%d3
    move.b  (%a0),%d3
    addq.l  #2,%a0
    and.w   #15,%d0
    cmp.w   #15,%d0
    bne.s   6f
5:  moveq   #0,%d2
    move.b  (%a0)+,%d2
    add.l   %d2,%d0
    cmp.b   #255,%d2
    beq.s   5b
6:  addq.l  #4,%d0
    move.l  %a1,%a4
    sub.l   %d3,%a4
7:  move.b  (%a4)+,(%a1)+
    subq.l  #1,%d0
    bne.s   7b
    bra.s   depack
9:  rts
    .even
away_end:
