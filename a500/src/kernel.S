| The parts that have to be fast, for the 68000: the ray caster, the loop over the screen's byte columns that
| calls the generated scalers, and the plotting of sprites. Arguments are passed in globals.

    .text

| ---- the caster -------------------------------------------------------------------------------------------------
| For each of the 64 columns: walk the map along the ray, and note the wall's scaler (colh), the address of its
| texture column (colptr) and its distance along the view (zbuf, 256 to the tile). Every cell passed is stamped, so
| that only the things in cells that can be seen are looked at.
|
| a0 map (4096 cells, then 4096 stamps)   a1 cell   d0 next x boundary   d1 next y boundary
| d2 ray length per tile in x   d3 in y   d4 step in x (+-1)   d5 step in y (+-64)   d6 cell   d7 stamp

    .globl cast_all
cast_all:
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    move.l  mapmem,%a0
    move.l  sine,%a3
    moveq   #0,%d7
    move.b  cast_stamp,%d7
    sub.l   %a5,%a5                         | twice the column
.Lcolumn:
    move.w  %a5,%d6
    move.l  colangle,%a2
    move.w  cast_angle,%d0
    add.w   (%a2,%d6.w),%d0
    and.w   #2047,%d0
    add.w   %d0,%d0
    move.l  delta,%a2
    move.w  (%a2,%d0.w),%d2                 | dx
    move.w  %d0,%d1
    sub.w   #1024,%d1
    and.w   #4095,%d1
    move.w  (%a2,%d1.w),%d3                 | dy
    move.w  (%a3,%d0.w),ray_sin
    move.w  %d0,%d1
    add.w   #1024,%d1
    and.w   #4095,%d1
    move.w  (%a3,%d1.w),ray_cos

    | the cell the player stands in
    move.w  cast_pz,%d6
    lsr.w   #8,%d6
    lsl.w   #6,%d6
    move.w  cast_px,%d0
    lsr.w   #8,%d0
    add.w   %d0,%d6
    lea     (%a0,%d6.w),%a1

    moveq   #0,%d0
    move.b  cast_px+1,%d0                   | the part of x within the tile
    moveq   #1,%d4
    tst.w   ray_cos
    bmi.s   .Lwest
    neg.w   %d0
    add.w   #256,%d0
    bra.s   .Lxside
.Lwest:
    moveq   #-1,%d4
.Lxside:
    mulu.w  %d2,%d0
    lsr.l   #8,%d0

    moveq   #0,%d1
    move.b  cast_pz+1,%d1
    moveq   #64,%d5
    tst.w   ray_sin
    bmi.s   .Lnorth
    neg.w   %d1
    add.w   #256,%d1
    bra.s   .Lyside
.Lnorth:
    moveq   #-64,%d5
.Lyside:
    mulu.w  %d3,%d1
    lsr.l   #8,%d1

.Lwalk:
    cmp.w   %d1,%d0
    bcc.s   .Lstepy
.Lstepx:
    adda.w  %d4,%a1
    move.b  %d7,4096(%a1)
    move.b  (%a1),%d6
    bne.s   .Lcellx
.Lpassx:
    add.w   %d2,%d0
    cmp.w   %d1,%d0
    bcs.s   .Lstepx
.Lstepy:
    adda.w  %d5,%a1
    move.b  %d7,4096(%a1)
    move.b  (%a1),%d6
    bne     .Lcelly
.Lpassy:
    add.w   %d3,%d1
    cmp.w   %d1,%d0
    bcc.s   .Lstepy
    bra.s   .Lstepx

| ---- something in the cell, entered across a boundary in x: the distance is d0
.Lcellx:
    tst.b   %d6
    bmi     .Ldoorx
    cmp.b   #65,%d6                         | a thing in the way (65) does not stop sight, a moving wall (66) is
    bcc.s   .Lpassx                         | drawn afterwards
    | a wall
    move.w  %d0,%d5                         | t
    move.w  ray_sin,%d1
    muls.w  %d5,%d1
    lsl.l   #2,%d1
    swap    %d1                             | t * sin
    add.w   cast_pz,%d1
    lsr.w   #3,%d1
    and.w   #31,%d1
    tst.w   %d4
    bpl.s   1f
    eor.w   #31,%d1
1:  and.w   #63,%d6
    move.w  %d4,%d0
    neg.w   %d0
    tst.b   (%a1,%d0.w)                     | the cell the ray came from: a door makes this its jamb
    bpl.s   2f
    moveq   #0,%d0
    move.w  jamb_ew,%d0
    bra     .Lhit
2:  move.l  walltex,%a2
    moveq   #0,%d0
    move.b  64(%a2,%d6.w),%d0
    bra     .Lhit

| ---- and across a boundary in y: the distance is d1
.Lcelly:
    tst.b   %d6
    bmi     .Ldoory
    cmp.b   #65,%d6
    bcc.s   .Lpassy
    move.w  ray_cos,%d0
    muls.w  %d1,%d0
    lsl.l   #2,%d0
    swap    %d0
    add.w   cast_px,%d0
    lsr.w   #3,%d0
    and.w   #31,%d0
    tst.w   %d5
    bmi.s   1f                              | looking north, left is west
    eor.w   #31,%d0
1:  move.w  %d1,%d3                         | t
    move.w  %d0,%d1                         | u
    move.w  %d5,%d0
    neg.w   %d0
    tst.b   (%a1,%d0.w)
    bpl.s   2f
    move.w  %d3,%d5
    moveq   #0,%d0
    move.w  jamb_ns,%d0
    bra     .Lhit
2:  move.w  %d3,%d5
    and.w   #63,%d6
    move.l  walltex,%a2
    moveq   #0,%d0
    move.b  (%a2,%d6.w),%d0
    bra     .Lhit

| ---- a door's cell. Its panel stands in the middle of the tile and slides into the wall.
.Ldoorx:
    and.w   #63,%d6
    move.l  %d5,%a6                         | d5 is the step in y: kept in a6
    move.w  %d6,%d5
    lsl.w   #2,%d5
    move.l  doorinfo,%a2
    tst.b   2(%a2,%d5.w)                    | does it stand across x?
    beq     2f                              | no: the ray passes, or meets it from y later
    move.w  %d2,%d5
    lsr.w   #1,%d5
    add.w   %d0,%d5                         | distance to the panel
    cmp.w   %d1,%d5
    bcc     2f                              | leaves the tile by the side first
    move.l  %d1,%a4
    move.w  %d5,%d1
    muls.w  ray_sin,%d1
    lsl.l   #2,%d1
    swap    %d1
    add.w   cast_pz,%d1
    and.w   #255,%d1
    lea     openness,%a2
    adda.w  %d6,%a2
    adda.w  %d6,%a2
    sub.w   (%a2),%d1
    bcs.s   1f
    lsr.w   #3,%d1
    move.l  doortex,%a2
    moveq   #0,%d0
    move.b  (%a2,%d6.w),%d0
    bra     .Lhit
1:  move.l  %a4,%d1
2:  move.l  %a6,%d5
    bra     .Lpassx

.Ldoory:
    and.w   #63,%d6
    move.l  %d5,%a6
    move.w  %d6,%d5
    lsl.w   #2,%d5
    move.l  doorinfo,%a2
    tst.b   2(%a2,%d5.w)
    bne     2f
    move.w  %d3,%d5
    lsr.w   #1,%d5
    add.w   %d1,%d5
    cmp.w   %d0,%d5
    bcc     2f
    move.l  %d0,%a4
    move.w  %d5,%d0
    muls.w  ray_cos,%d0
    lsl.l   #2,%d0
    swap    %d0
    add.w   cast_px,%d0
    and.w   #255,%d0
    lea     openness,%a2
    adda.w  %d6,%a2
    adda.w  %d6,%a2
    sub.w   (%a2),%d0
    bcs.s   1f
    lsr.w   #3,%d0
    move.w  %d0,%d1
    move.l  doortex,%a2
    moveq   #0,%d0
    move.b  (%a2,%d6.w),%d0
    bra     .Lhit
1:  move.l  %a4,%d0
2:  move.l  %a6,%d5
    bra     .Lpassy

| ---- d5 distance along the ray, d1 column of the texture, d0 texture
.Lhit:
    move.w  %a5,%d6
    move.l  colcos,%a2
    mulu.w  (%a2,%d6.w),%d5
    add.l   %d5,%d5
    swap    %d5                             | distance along the view
    lea     zbuf,%a2
    move.w  %d5,(%a2,%d6.w)
    lsr.w   #2,%d5
    cmp.w   #6143,%d5
    bls.s   1f
    move.w  #6143,%d5
1:  move.l  heightof,%a2
    moveq   #0,%d2
    move.b  (%a2,%d5.w),%d2
    lea     colh,%a2
    move.w  %d2,(%a2,%d6.w)
    lsl.w   #5,%d0
    add.w   %d1,%d0
    add.w   %d0,%d0
    add.w   %d0,%d0
    lea     column_at,%a2                   | columns of the walls that are ready to draw
    move.l  (%a2,%d0.w),%d2
    beq.s   .Lmissing
.Lready:
    move.l  %d2,%a2
    move.b  %d7,-1(%a2)                     | in use in this picture
    add.w   %d6,%d6
    lea     colptr,%a2
    move.l  %d2,(%a2,%d6.w)

    addq.w  #2,%a5
    cmp.w   #128,%a5
    bne     .Lcolumn
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    rts

.Lmissing:
    move.l  %a0,-(%sp)
    ext.l   %d0
    move.l  %d0,-(%sp)
    jsr     make_column                     | keeps d2-d7 and a2-a6
    addq.l  #4,%sp
    move.l  (%sp)+,%a0
    move.l  %d0,%d2
    bra.s   .Lready

| ---- a column of a wall made ready --------------------------------------------------------------------------------
| expand_column(32 colours times four, to, wide): to 32 longwords (planes 0 to 3 of a row) for the left half of a byte,
| 32 for the right half and 32 for both. wide: a longword with the four plane bytes of each colour.

    .globl expand_column
expand_column:
    move.l  4(%sp),%a0
    move.l  8(%sp),%a1
    movem.l %d2-%d5/%a2,-(%sp)
    move.l  32(%sp),%a2
    move.l  #0x0f0f0f0f,%d3
    moveq   #0,%d0
    moveq   #31,%d4
1:  move.b  (%a0)+,%d0
    move.l  (%a2,%d0.w),%d1
    move.l  %d1,256(%a1)
    move.l  %d1,%d2
    and.l   %d3,%d2
    move.l  %d2,128(%a1)
    eor.l   %d2,%d1
    move.l  %d1,(%a1)+
    dbra    %d4,1b
    movem.l (%sp)+,%d2-%d5/%a2
    rts

| ---- who is in sight ----------------------------------------------------------------------------------------------
| find_seen(tiles, how many, stamps by tile, stamp, found): the numbers of those on tiles stamped in this picture.

    .globl find_seen
find_seen:
    movem.l %d2-%d4/%a2,-(%sp)
    move.l  20(%sp),%a0                     | the tiles
    move.l  24(%sp),%d2
    move.l  28(%sp),%a1
    move.l  32(%sp),%d1
    move.l  36(%sp),%a2
    move.w  %d2,%d3
    move.l  %a2,%d4
    subq.w  #1,%d2
    bcs.s   3f
1:  move.w  (%a0)+,%d0
    cmp.b   (%a1,%d0.w),%d1
2:  dbeq    %d2,1b
    bne.s   3f
    move.w  %d3,%d0
    subq.w  #1,%d0
    sub.w   %d2,%d0
    move.w  %d0,(%a2)+
    dbra    %d2,1b
3:  move.l  %a2,%d0
    sub.l   %d4,%d0
    lsr.l   #1,%d0
    movem.l (%sp)+,%d2-%d4/%a2
    rts

    .equ MERGE_FROM, 8                      | the first height that is put together

| ---- the walls ----------------------------------------------------------------------------------------------------
| Two columns of four dots share a byte of the screen. Where both have the same height and texture column the whole
| byte is written at once; otherwise the left one is written and the right one OR-ed into it. The view was cleared.

    .globl draw_walls
draw_walls:                                 | draw_walls(screen)
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    move.l  48(%sp),%a2
    addq.l  #4,%a2                          | the view starts at byte 4
    lea     colh,%a3
    lea     colptr,%a4
    lea     scalers,%a5                     | for each height: the writing scaler, the OR-ing one
    moveq   #31,%d7
.Lpair:
    move.w  (%a3)+,%d4                      | left height
    move.w  (%a3)+,%d5
    move.l  (%a4)+,%d6                      | left texture column
    move.l  (%a4)+,%a1                      | right
    lsl.w   #3,%d4
    lsl.w   #3,%d5
    move.l  %a2,%a0
    cmp.w   %d4,%d5
    bne     .Lapart
    cmp.l   %a1,%d6
    bne.s   .Lmerge
    lea     256(%a1),%a1                    | both halves: the third table
.Lonce:
    move.l  (%a5,%d4.w),%a6
    jsr     (%a6)
    addq.l  #1,%a2
    dbra    %d7,.Lpair
    bra     .Ldone
    | the same height but other columns: put together first, they are written in one go. Low ones are not worth it
.Lmerge:
    cmp.w   #MERGE_FROM*8,%d4
    bcs     .Lapart
    move.l  %d6,%a6
    lea     128(%a1),%a1
    move.l  %a3,%d5
    lea     merged,%a3
    .rept   32
    move.l  (%a6)+,%d0
    or.l    (%a1)+,%d0
    move.l  %d0,(%a3)+
    .endr
    move.l  %d5,%a3
    lea     merged,%a1
    bra     .Lonce
.Lapart:
    move.l  %a1,%d5                         | keep the right column over the call
    move.l  %d6,%a1
    move.l  (%a5,%d4.w),%a6
    jsr     (%a6)
    move.l  %d5,%a1
    lea     128(%a1),%a1
    move.w  -2(%a3),%d5                     | the right height once more
    lsl.w   #3,%d5
    move.l  %a2,%a0
    move.l  4(%a5,%d5.w),%a6
    jsr     (%a6)
    addq.l  #1,%a2
    dbra    %d7,.Lpair
.Ldone:
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    rts

| ---- sprites ------------------------------------------------------------------------------------------------------
| plot_pair(screen byte of the first row, left texels, right texels, rows, v, v step): one byte column of a sprite.
| v is 8.8. pairtab: eight bytes for each (left << 4 | right): the four planes, then the bits of the screen to keep.

    .globl plot_pair
plot_pair:
    movem.l %d2-%d7/%a2-%a3,-(%sp)
    movem.l 36(%sp),%a0-%a2                 | screen, left, right
    move.l  48(%sp),%d7                     | rows
    move.l  52(%sp),%d5                     | v
    move.l  56(%sp),%d6                     | step
    lea     pairtab,%a3
    subq.w  #1,%d7
.Lrow:
    move.w  %d5,%d0
    lsr.w   #8,%d0
    moveq   #0,%d1
    move.b  (%a1,%d0.w),%d1
    lsl.w   #4,%d1
    or.b    (%a2,%d0.w),%d1
    beq.s   .Lskip                          | both clear
    lsl.w   #3,%d1
    move.l  (%a3,%d1.w),%d2                 | planes 0 to 3
    move.b  4(%a3,%d1.w),%d3                | what stays
    bne.s   .Lblend
    move.b  %d2,120(%a0)
    lsr.w   #8,%d2
    move.b  %d2,80(%a0)
    swap    %d2
    move.b  %d2,40(%a0)
    lsr.w   #8,%d2
    move.b  %d2,(%a0)
    bra.s   .Lskip
.Lblend:
    move.b  120(%a0),%d4
    and.b   %d3,%d4
    or.b    %d2,%d4
    move.b  %d4,120(%a0)
    lsr.w   #8,%d2
    move.b  80(%a0),%d4
    and.b   %d3,%d4
    or.b    %d2,%d4
    move.b  %d4,80(%a0)
    swap    %d2
    move.b  40(%a0),%d4
    and.b   %d3,%d4
    or.b    %d2,%d4
    move.b  %d4,40(%a0)
    lsr.w   #8,%d2
    move.b  (%a0),%d4
    and.b   %d3,%d4
    or.b    %d2,%d4
    move.b  %d4,(%a0)
.Lskip:
    lea     160(%a0),%a0
    add.w   %d6,%d5
    dbra    %d7,.Lrow
    movem.l (%sp)+,%d2-%d7/%a2-%a3
    rts

    .bss
    .even
merged:     .skip 128
ray_sin:    .skip 2
ray_cos:    .skip 2
