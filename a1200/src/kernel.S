| The fast parts of the Amiga 1200 version, for the 68020: the ray caster, the walls, the plotting of pictures and
| the conversion of the chunky picture to bitplanes.
|
| The chunky picture is 160 by 80 bytes, a colour number each. Column x of it lies at byte
| (x & ~15) | ((x & 3) << 2) | ((x >> 2) & 3) of its row, so that the conversion needs only two rounds of merging.

    .equ WIDTH, 160

    .text

| ---- the caster -------------------------------------------------------------------------------------------------
| For each of the 160 columns: the wall's height in rows (colh), the address of its texture column (colptr) and its
| distance along the view (zbuf, 256 to the tile). Every other column walks the map along its ray; one between two
| that met the same face of the same cell meets it too, and its distance and place follow from the face alone.
| Every cell passed is stamped, so that only the things in cells that can be seen are looked at. Angles are 4096 to
| a turn.
|
| a0 map (4096 cells, then 4096 stamps)   a1 cell   d0 next x boundary   d1 next y boundary
| d2 ray length per tile in x   d3 in y   d4 step in x (+-1)   d5 step in y (+-64)   d6 cell   d7 stamp

    .globl cast_all
cast_all:
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    move.l  mapmem,%a0
    moveq   #0,%d7
    move.b  cast_stamp,%d7
    clr.w   cast_col
1:  bsr     cast_one
    addq.w  #2,cast_col
    cmp.w   #WIDTH,cast_col
    bcs.s   1b
    move.w  #WIDTH-1,cast_col               | the last has no neighbour on its right
    bsr     cast_one
    move.w  #1,cast_col
.Lbetween:
    move.w  cast_col,%d6
    lea     hit_key,%a2
    move.w  -2(%a2,%d6.w*2),%d0
    beq.s   1f
    cmp.w   2(%a2,%d6.w*2),%d0
    beq.s   2f
1:  move.l  mapmem,%a0
    moveq   #0,%d7
    move.b  cast_stamp,%d7
    bsr     cast_one
    bra.s   3f
2:  bsr     cast_face
3:  addq.w  #2,cast_col
    cmp.w   #WIDTH-1,cast_col
    bcs.s   .Lbetween
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    rts

| The column cast_col against the face named d0: cell + 1, and 0x4000 if it is crossed going north or south.
cast_face:
    move.w  %d0,this_key
    add.w   %d6,%d6
    move.l  colangle,%a2
    move.w  cast_angle,%d4
    add.w   (%a2,%d6.w),%d4
    and.w   #4095,%d4
    add.w   %d4,%d4                         | the angle as a place in the tables
    lea     hit_page,%a2
    moveq   #0,%d7
    move.w  -2(%a2,%d6.w),%d7               | the neighbour's page
    move.w  %d0,%d2
    and.w   #0x3fff,%d2
    subq.w  #1,%d2                          | the cell
    move.l  sine,%a2
    move.w  %d4,%d3
    add.w   #2048,%d3
    and.w   #8191,%d3
    move.w  (%a2,%d3.w),%d3                 | cos
    move.w  (%a2,%d4.w),%d6                 | sin
    move.l  delta,%a2
    btst    #14,%d0
    bne.s   .Lfacey
    move.w  (%a2,%d4.w),%d5
    and.w   #63,%d2
    tst.w   %d3
    bpl.s   1f
    addq.w  #1,%d2
1:  lsl.w   #8,%d2
    sub.w   cast_px,%d2
    bpl.s   2f
    neg.w   %d2
2:  mulu.w  %d2,%d5
    lsr.l   #8,%d5                          | t
    move.w  %d6,%d1
    muls.w  %d5,%d1
    lsl.l   #2,%d1
    swap    %d1
    add.w   cast_pz,%d1
    lsr.w   #2,%d1
    and.w   #63,%d1
    tst.w   %d3
    bpl.s   .Lfaced
    eor.w   #63,%d1
    bra.s   .Lfaced
.Lfacey:
    sub.w   #2048,%d4
    and.w   #8191,%d4
    move.w  (%a2,%d4.w),%d5
    lsr.w   #6,%d2
    tst.w   %d6
    bpl.s   1f
    addq.w  #1,%d2
1:  lsl.w   #8,%d2
    sub.w   cast_pz,%d2
    bpl.s   2f
    neg.w   %d2
2:  mulu.w  %d2,%d5
    lsr.l   #8,%d5
    move.w  %d3,%d1
    muls.w  %d5,%d1
    lsl.l   #2,%d1
    swap    %d1
    add.w   cast_px,%d1
    lsr.w   #2,%d1
    and.w   #63,%d1
    tst.w   %d6
    bmi.s   .Lfaced
    eor.w   #63,%d1
.Lfaced:
    move.l  %d7,%d0
    bra     .Lhit

| The column cast_col, walked.
cast_one:
    move.w  cast_col,%d6
    add.w   %d6,%d6
    move.l  colangle,%a2
    move.w  cast_angle,%d0
    add.w   (%a2,%d6.w),%d0
    and.w   #4095,%d0
    add.w   %d0,%d0
    move.l  delta,%a2
    move.w  (%a2,%d0.w),%d2                 | dx
    move.w  %d0,%d1
    sub.w   #2048,%d1
    and.w   #8191,%d1
    move.w  (%a2,%d1.w),%d3                 | dy
    move.l  sine,%a2
    move.w  (%a2,%d0.w),ray_sin
    move.w  %d0,%d1
    add.w   #2048,%d1
    and.w   #8191,%d1
    move.w  (%a2,%d1.w),ray_cos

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
    cmp.b   #65,%d6                         | a thing (65) or a moving wall (66) does not stop the walk
    beq.s   .Lpassx
    cmp.b   #66,%d6
    beq.s   .Lpassx
    tst.b   %d6
    bmi     .Ldoorx
    | a wall
    move.w  %d0,%d5                         | t
    move.w  ray_sin,%d1
    muls.w  %d5,%d1
    lsl.l   #2,%d1
    swap    %d1                             | t * sin
    add.w   cast_pz,%d1
    lsr.w   #2,%d1
    and.w   #63,%d1
    tst.w   %d4
    bpl.s   1f
    eor.w   #63,%d1
1:  and.w   #63,%d6
    move.w  %a1,%d0
    sub.w   %a0,%d0
    addq.w  #1,%d0
    move.w  %d0,this_key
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
    cmp.b   #65,%d6
    beq.s   .Lpassy
    cmp.b   #66,%d6
    beq.s   .Lpassy
    tst.b   %d6
    bmi     .Ldoory
    move.w  ray_cos,%d0
    muls.w  %d1,%d0
    lsl.l   #2,%d0
    swap    %d0
    add.w   cast_px,%d0
    lsr.w   #2,%d0
    and.w   #63,%d0
    tst.w   %d5
    bmi.s   1f                              | looking north, left is west
    eor.w   #63,%d0
1:  move.w  %d1,%d3                         | t
    move.w  %d0,%d1                         | u
    move.w  %a1,%d0
    sub.w   %a0,%d0
    add.w   #0x4001,%d0
    move.w  %d0,this_key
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
    clr.w   this_key                        | a door's column is always walked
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
    lsr.w   #2,%d1
    move.l  doortex,%a2
    moveq   #0,%d0
    move.b  (%a2,%d6.w),%d0
    bra     .Lhit
1:  move.l  %a4,%d1
2:  move.l  %a6,%d5
    bra     .Lpassx

.Ldoory:
    clr.w   this_key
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
    lsr.w   #2,%d0
    move.w  %d0,%d1
    move.l  doortex,%a2
    moveq   #0,%d0
    move.b  (%a2,%d6.w),%d0
    bra     .Lhit
1:  move.l  %a4,%d0
2:  move.l  %a6,%d5
    bra     .Lpassy

| ---- d5 distance along the ray, d1 column of the texture, d0 page
.Lhit:
    move.w  cast_col,%d6
    add.w   %d6,%d6
    lea     hit_key,%a2
    move.w  this_key,(%a2,%d6.w)
    lea     hit_page,%a2
    move.w  %d0,(%a2,%d6.w)
    move.l  colcos,%a2
    mulu.w  (%a2,%d6.w),%d5
    add.l   %d5,%d5
    swap    %d5                             | distance along the view
    lea     zbuf,%a2
    move.w  %d5,(%a2,%d6.w)
    cmp.w   #48,%d5
    bcc.s   1f
    moveq   #48,%d5
1:  move.l  #HEIGHT_SCALE*256,%d2
    divu.w  %d5,%d2                         | rows
    lea     colh,%a2
    move.w  %d2,(%a2,%d6.w)
    lea     texbase,%a2
    move.l  (%a2,%d0.w*4),%d2
    lsl.w   #6,%d1
    ext.l   %d1
    add.l   %d1,%d2
    lea     colptr,%a2
    move.l  %d2,(%a2,%d6.w*2)

    rts

| ---- a strip of texels ----------------------------------------------------------------------------------------------
| a0 first byte, a1 texels, d0 place in the texels (fraction in the upper word, whole in the lower), d1 step (the
| same way round), d2 = 0, d3 rows (more than 0). Uses d4, a2 and moves a0 and d0 on.
strip:
    move.w  %d3,%d4
    neg.w   %d4
    and.w   #7,%d4                          | places of the unrolled loop to leave out
    addq.w  #7,%d3
    lsr.w   #3,%d3
    subq.w  #1,%d3
    move.w  %d4,%a2
    mulu.w  #WIDTH,%d4
    suba.w  %d4,%a0
    move.w  %a2,%d4
    move.l  %pc@(.Lentries,%d4.w:4),%a2
    jmp     (%a2)
    .balign 4
.Lentries:
    .long   .Lr0, .Lr1, .Lr2, .Lr3, .Lr4, .Lr5, .Lr6, .Lr7
    .macro  texel n
.Lr\n:
    move.b  (%a1,%d0.w),\n*WIDTH(%a0)
    add.l   %d1,%d0
    addx.w  %d2,%d0
    .endm
    texel   0
    texel   1
    texel   2
    texel   3
    texel   4
    texel   5
    texel   6
    texel   7
    lea     8*WIDTH(%a0),%a0
    dbra    %d3,.Lr0
    rts

| draw_strip(first byte, texels, v (16.16), step (16.16), rows)
    .globl draw_strip
draw_strip:
    movem.l %d2-%d4/%a2,-(%sp)
    move.l  20(%sp),%a0
    move.l  24(%sp),%a1
    move.l  28(%sp),%d0
    move.l  32(%sp),%d1
    move.l  36(%sp),%d3
    swap    %d0
    swap    %d1
    moveq   #0,%d2
    bsr     strip
    movem.l (%sp)+,%d2-%d4/%a2
    rts

| draw_posts(the column's byte in row 0, first run, top, height, v step): the runs of one column of a picture, scaled
| to `height` rows from `top`, cut to the view. A run: first row, rows, texels; 255 ends.
    .globl draw_posts
draw_posts:
    movem.l %d2-%d7/%a2-%a4,-(%sp)
    move.l  40(%sp),%a4
    move.l  44(%sp),%a3
    move.l  48(%sp),%d5                     | top
    move.l  52(%sp),%d6                     | height
    move.l  56(%sp),%d7                     | step
    moveq   #0,%d2
.Lpost:
    moveq   #0,%d0
    move.b  (%a3)+,%d0                      | first
    cmp.b   #255,%d0
    beq.s   .Lposted
    moveq   #0,%d1
    move.b  (%a3)+,%d1                      | rows of texels
    lea     (%a3),%a1
    adda.w  %d1,%a3
    add.w   %d0,%d1
    mulu.w  %d6,%d1
    add.l   #31,%d1
    asr.l   #6,%d1
    add.w   %d5,%d1                         | y1
    move.w  %d0,%d3
    mulu.w  %d6,%d3
    add.l   #31,%d3
    asr.l   #6,%d3
    add.w   %d5,%d3                         | y0 (from here on d3)
    bpl.s   1f
    moveq   #0,%d3
1:  cmp.w   #80,%d1
    ble.s   2f
    moveq   #80,%d1
2:  sub.w   %d3,%d1                         | rows
    ble.s   .Lpost
    move.w  %d3,%d4
    mulu.w  #WIDTH,%d4
    lea     (%a4,%d4.w),%a0
    move.w  %d3,%d4
    sub.w   %d5,%d4
    ext.l   %d4                             | rows of the picture above y0
    mulu.l  %d7,%d4
    move.l  %d7,%d3
    lsr.l   #1,%d3
    add.l   %d3,%d4
    swap    %d0
    clr.w   %d0
    sub.l   %d0,%d4                         | from the run's first texel
    bpl.s   3f
    moveq   #0,%d4
3:  move.l  %d4,%d0
    swap    %d0
    move.w  %d1,%d3
    move.l  %d7,%d1
    swap    %d1
    bsr     strip
    bra.s   .Lpost
.Lposted:
    movem.l (%sp)+,%d2-%d7/%a2-%a4
    rts

| ---- the walls ------------------------------------------------------------------------------------------------------
| draw_walls(chunky, first row that is not ceiling in every column, ceiling colour, floor colour)
| Draws each column between that row and its mirror: ceiling, wall, floor. The rows outside are filled by fill_rows.

    .globl draw_walls
draw_walls:
    movem.l %d2-%d7/%a2-%a6,-(%sp)
    move.l  48(%sp),%a3                     | chunky
    move.l  52(%sp),%d7                     | top of the band
    move.l  56(%sp),%d5                     | ceiling
    move.l  60(%sp),%d6                     | floor
    lea     colh,%a4
    lea     colptr,%a5
    lea     column_at,%a6
    move.w  %d7,band_rows
    mulu.w  #WIDTH,%d7
    move.l  %d7,band
    moveq   #0,%d7                          | column
.Lwall:
    move.w  (%a4)+,%d4                      | height
    move.l  (%a5)+,%a1
    move.w  (%a6)+,%d0
    lea     (%a3,%d0.w),%a0
    adda.l  band,%a0
    moveq   #0,%d2
    cmp.w   #80,%d4
    bcc.s   .Lclose

    | ceiling from the band's top to the wall's
    move.w  #80,%d0
    sub.w   %d4,%d0
    lsr.w   #1,%d0                          | top of the wall
    sub.w   band_rows,%d0
    bra.s   2f
1:  move.b  %d5,(%a0)
    lea     WIDTH(%a0),%a0
2:  dbra    %d0,1b
    | the wall: the step in the texture is 64 / height
    tst.w   %d4
    beq.s   .Lfloor
    move.l  #64<<16,%d1
    moveq   #0,%d0
    move.w  %d4,%d0
    divu.l  %d0,%d1
    move.l  %d1,%d0
    lsr.l   #1,%d0
    swap    %d0
    swap    %d1
    move.w  %d4,%d3
    move.w  %d4,under
    bsr     strip
    move.w  under,%d4
.Lfloor:
    | the rows under the wall, down to the band's end
    move.w  #81,%d1
    sub.w   %d4,%d1
    lsr.w   #1,%d1
    sub.w   band_rows,%d1
    bra.s   4f
3:  move.b  %d6,(%a0)
    lea     WIDTH(%a0),%a0
4:  dbra    %d1,3b
    bra.s   .Lnext

.Lclose:
    | the wall fills the view: the texture begins part way down
    move.l  %a3,%a0
    move.w  -2(%a6),%d0
    adda.w  %d0,%a0
    move.l  #64<<16,%d1
    moveq   #0,%d0
    move.w  %d4,%d0
    divu.l  %d0,%d1
    sub.w   #80,%d4
    lsr.w   #1,%d4
    moveq   #0,%d0
    move.w  %d4,%d0
    mulu.l  %d1,%d0
    move.l  %d1,%d3
    lsr.l   #1,%d3
    add.l   %d3,%d0
    swap    %d0
    swap    %d1
    moveq   #80,%d3
    bsr     strip
.Lnext:
    addq.w  #1,%d7
    cmp.w   #WIDTH,%d7
    bne     .Lwall
    movem.l (%sp)+,%d2-%d7/%a2-%a6
    rts

| fill_rows(first byte, rows, colour in all four bytes)
    .globl fill_rows
fill_rows:
    move.l  4(%sp),%a0
    move.l  8(%sp),%d1
    move.l  12(%sp),%d0
    bra.s   2f
1:  .rept   WIDTH/4
    move.l  %d0,(%a0)+
    .endr
2:  dbra    %d1,1b
    rts

| ---- chunky to planar -------------------------------------------------------------------------------------------------
| c2p(chunky, planes, rows): rows of 160 colour numbers to 8 interleaved planes of 40 bytes, each number two dots wide.
| One round takes 16 numbers: d0 holds those at 0,4,8,12 of them, d1 1,5,9,13, d2 2,6,10,14, d3 3,7,11,15. Merging
| by nibbles and then by pairs of bits leaves in each register two bits of all sixteen numbers, in order; spreading
| each bit over two dots gives a long of one plane.

    .macro  merge a, b, shift, mask
    move.l  \b,%d4
    lsr.l   #\shift,%d4
    eor.l   \a,%d4
    and.l   \mask,%d4
    eor.l   %d4,\a
    lsl.l   #\shift,%d4
    eor.l   %d4,\b
    .endm

    .macro  spread reg, high, low
    move.l  \reg,%d4
    and.l   %d7,%d4                         | the lower plane's bits
    eor.l   %d4,\reg                        | the higher plane's
    move.l  %d4,%a3
    add.l   %d4,%d4
    add.l   %a3,%d4
    move.l  %d4,\low(%a1)
    move.l  \reg,%d4
    lsr.l   #1,%d4
    or.l    %d4,\reg
    move.l  \reg,\high(%a1)
    .endm

    .globl c2p
c2p:
    movem.l %d2-%d7/%a2-%a3,-(%sp)
    move.l  36(%sp),%a0
    move.l  40(%sp),%a1
    move.l  #0x0f0f0f0f,%d5
    move.l  #0x33333333,%d6
    move.l  #0x55555555,%d7
    move.l  44(%sp),%d0
    subq.w  #1,%d0
    move.w  %d0,%a2
.Lline:
    moveq   #9,%d0
    move.w  %d0,groups
    .balignw 4, 0x4e71                      | NOPs: zeroes here would be run as an instruction
.Lgroup:
    movem.l (%a0)+,%d0-%d3
    merge   %d0, %d2, 4, %d5
    merge   %d1, %d3, 4, %d5
    merge   %d0, %d1, 2, %d6
    merge   %d2, %d3, 2, %d6
    spread  %d0, 280, 240
    spread  %d1, 200, 160
    spread  %d2, 120, 80
    spread  %d3, 40, 0
    addq.l  #4,%a1
    subq.w  #1,groups
    bpl     .Lgroup
    lea     280(%a1),%a1
    move.w  %a2,%d0
    subq.w  #1,%a2
    dbra    %d0,.Lline
    movem.l (%sp)+,%d2-%d7/%a2-%a3
    rts

    .bss
    .balign 4
band:       .skip 4
cast_col:   .skip 2
ray_sin:    .skip 2
ray_cos:    .skip 2
under:      .skip 2
this_key:   .skip 2
hit_key:    .skip 2*WIDTH
hit_page:   .skip 2*WIDTH
band_rows:  .skip 2
groups:     .skip 2
