; BevyWolf on a stock PAL C64: walls and doors of floor 1.
;
; The screen is a high resolution bitmap that never changes: the upper four lines of every cell are set
; bits, the lower four clear. A byte of screen memory therefore colours two blocks of 8 by 4 dots, and a
; picture is 800 bytes. Two screen memories take turns. One ray is cast for each of the 40 columns, and
; an unrolled painter for the wall's height writes the column, ceiling and floor included.

.include "data.inc"
.include "painters.inc"

.segment "LOADADDR"
    .word $0801

SCREEN0 = $4000
BITMAP  = $6000
RADIUS  = 64            ; the player's half width, 256 to the tile
PASSABLE = 210          ; a door this far open may be walked through
TURN    = 7             ; 1024 to the turn, for each 50th of a second
WALK    = 14            ; 256 to the tile, for each 50th of a second

; Kept at a fixed place for the checks on the PC.
px       = $0340
pz       = $0342
angle    = $0344
flags    = $0346        ; 1: paint every column, 2: turn by itself
pictures = $0348
castsum  = $034a        ; cycles, four bytes
paintsum = $034e
shown    = $0352        ; which screen memory is in view
doorstate = $0700       ; 0 shut, 1 opening, 2 open, 3 closing
dooropen  = $0740
doortime  = $0780
colp      = $07c0       ; painter for every column
colt      = $06a0       ; texture number * 16 + column
oldp      = $0600       ; what each screen memory holds, 40 each
oldt      = $0650

.zeropage
frames:  .res 1
pending: .res 1
next:    .res 1         ; value of $d018 for the flip
back:    .res 1         ; 0 or 1
last:    .res 1
steps:   .res 1
colx:    .res 1
ray:     .res 2
sidex:   .res 2
sidez:   .res 2
dx:      .res 2
dz:      .res 2
sx:      .res 2
sz:      .res 2
mp:      .res 2
dist:    .res 2
negx:    .res 1
negz:    .res 1
rx:      .res 1
rz:      .res 1
rx256:   .res 1         ; the table index is 256
rz256:   .res 1
cx:      .res 1         ; |cos| and |sin| of the ray, 256 is one
cz:      .res 1
door:    .res 1         ; the cell just left holds a door: 1 across x, 2 across z
m:       .res 1
a1:      .res 1
prod:    .res 2
val:     .res 2
res:     .res 2
u:       .res 1
tmp:     .res 4
nx:      .res 2
nz:      .res 2
fire:    .res 1
now:     .res 4
stamp:   .res 4

.code
    ; 10 SYS 2064
    .word $080b, 10
    .byte $9e, "2064", 0
    .word 0
    .res 2064 - $080d, 0

start:
    sei
    cld
    ldx #$ff
    txs
    lda #$35
    sta $01             ; RAM everywhere but the chips
    lda #$7f
    sta $dc0d
    sta $dd0d
    lda $dc0d
    lda $dd0d
    lda #0
    sta $dc02           ; port 2 is read, the keyboard is not used
    sta $d015
    sta $d020
    sta $d021
    ldx #<irq
    ldy #>irq
    stx $fffe
    sty $ffff
    ldx #<nmi
    ldy #>nmi
    stx $fffa
    sty $fffb

    ; the bitmap, and empty screens
    lda #<BITMAP
    sta mp
    lda #>BITMAP
    sta mp+1
    ldx #32
@page:
    ldy #0
@byte:
    tya
    and #4
    beq @upper
    lda #0
    beq @put
@upper:
    lda #$ff
@put:
    sta (mp),y
    iny
    bne @byte
    inc mp+1
    dex
    bne @page
    ldx #0
    txa
@clear:
    sta SCREEN0,x
    sta SCREEN0+$100,x
    sta SCREEN0+$200,x
    sta SCREEN0+$300,x
    sta SCREEN0+$400,x
    sta SCREEN0+$500,x
    sta SCREEN0+$600,x
    sta SCREEN0+$700,x
    inx
    bne @clear

    ldx #0
    lda #0
@doors:
    sta doorstate,x
    sta dooropen,x
    inx
    cpx #64
    bne @doors
    ldx #79
    lda #$ff
@old:
    sta oldp,x
    sta oldt,x
    dex
    bpl @old

    lda #<START_X
    sta px
    lda #>START_X
    sta px+1
    lda #<START_Z
    sta pz
    lda #>START_Z
    sta pz+1
    lda #<START_ANGLE
    sta angle
    lda #>START_ANGLE
    sta angle+1
    ldx #11
    lda #0
@zero:
    sta flags,x
    dex
    bpl @zero
    sta frames
    sta last
    sta pending
    sta fire
    sta shown
    lda #1
    sta back

    ; CIA 2 counts cycles: timer B counts the underflows of timer A
    lda #$ff
    sta $dd04
    sta $dd05
    sta $dd06
    sta $dd07
    lda #$51
    sta $dd0f
    lda #$11
    sta $dd0e

    lda $dd00
    and #$fc
    ora #$02            ; the VIC sees $4000-$7FFF
    sta $dd00
    lda #$08
    sta $d018
    lda #$08
    sta $d016
    lda #251
    sta $d012
    lda #$3b
    sta $d011
    lda #1
    sta $d01a
    sta $d019
    cli

main:
    lda frames
    tax
    sec
    sbc last
    stx last
    cmp #9
    bcc @few
    lda #8
@few:
    sta steps
    jsr input
    jsr doors
    lda flags
    and #2
    beq @still
    lda angle
    clc
    adc #8
    sta angle
    lda angle+1
    adc #0
    and #3
    sta angle+1
@still:
    jsr readclock
    ldx #3
@s1:
    lda now,x
    sta stamp,x
    dex
    bpl @s1
    lda #39
    sta colx
@cast:
    jsr cast
    dec colx
    bpl @cast
    jsr readclock
    ldx #<(castsum - $0340)
    jsr addclock
@wait:
    lda pending
    bne @wait
    jsr readclock
    ldx #3
@s2:
    lda now,x
    sta stamp,x
    dex
    bpl @s2
    jsr paint
    jsr readclock
    ldx #<(paintsum - $0340)
    jsr addclock
    lda back
    asl
    asl
    asl
    asl
    ora #$08
    sta next
    lda back
    sta shown
    eor #1
    sta back
    lda #1
    sta pending
    inc pictures
    bne @loop
    inc pictures+1
@loop:
    jmp main

irq:
    pha
    lda #1
    sta $d019
    inc frames
    lda pending
    beq @done
    lda next
    sta $d018
    lda #0
    sta pending
@done:
    pla
nmi:
    rti

; The running cycle count, which goes down.
readclock:
    lda $dd07
    sta now+3
    lda $dd06
    sta now+2
    lda $dd05
    sta now+1
    lda $dd04
    sta now
    lda $dd05
    cmp now+1
    bne readclock
    lda $dd06
    cmp now+2
    bne readclock
    rts

; Adds stamp - now to the four bytes at $0340+x.
addclock:
    sec
    lda stamp
    sbc now
    sta tmp
    lda stamp+1
    sbc now+1
    sta tmp+1
    lda stamp+2
    sbc now+2
    sta tmp+2
    lda stamp+3
    sbc now+3
    sta tmp+3
    clc
    lda $0340,x
    adc tmp
    sta $0340,x
    lda $0341,x
    adc tmp+1
    sta $0341,x
    lda $0342,x
    adc tmp+2
    sta $0342,x
    lda $0343,x
    adc tmp+3
    sta $0343,x
    rts

; prod = A * m, by quarter squares. Keeps X.
mul8:
    sta a1
    sec
    sbc m
    bcs @positive
    eor #$ff
    adc #1
@positive:
    tay
    stx tmp+3
    lda a1
    clc
    adc m
    tax
    bcs @big
    lda sq_lo,x
    sec
    sbc sq_lo,y
    sta prod
    lda sq_hi,x
    sbc sq_hi,y
    sta prod+1
    ldx tmp+3
    rts
@big:
    lda sq_lo+256,x
    sec
    sbc sq_lo,y
    sta prod
    lda sq_hi+256,x
    sbc sq_hi,y
    sta prod+1
    ldx tmp+3
    rts

; res = val * m / 256. Keeps X. The factor m is written into the low bytes of the table addresses, so that
; each product is two table reads apart: a * m = sq(a + m) - sq(a - m).
mul16:
    lda m
    sta p1+1
    sta p2+1
    sta p3+1
    sta p4+1
    eor #$ff
    sta n1+1
    sta n2+1
    sta n3+1
    sta n4+1
    ldy val
    sec
p1: lda sq_lo,y
n1: sbc nsq_lo,y
p2: lda sq_hi,y
n2: sbc nsq_hi,y
    sta res
    ldy val+1
    sec
p3: lda sq_lo,y
n3: sbc nsq_lo,y
    sta res+1
p4: lda sq_hi,y
n4: sbc nsq_hi,y
    tay
    lda res+1
    clc
    adc res
    sta res
    tya
    adc #0
    sta res+1
    rts

; From ray (0..1023): signs, table indices, |cos| and |sin|.
direction:
    lda #0
    sta rx256
    sta rz256
    sta negx
    sta negz
    lda ray+1
    and #3
    beq @signs
    cmp #1
    bne @two
    inc negx
    bne @signs
@two:
    cmp #2
    bne @three
    inc negx
    inc negz
    bne @signs
@three:
    inc negz
@signs:
    lda ray+1
    and #1
    bne @odd
    lda ray
    sta rx
    eor #$ff
    clc
    adc #1
    sta rz
    bne @look
    inc rz256
    bne @look
@odd:
    lda ray
    sta rz
    eor #$ff
    clc
    adc #1
    sta rx
    bne @look
    inc rx256
@look:
    lda rx256
    bne @cx0
    ldy rx
    lda cosine,y
    bne @cx
@cx0:
    lda #0
@cx:
    sta cx
    lda rz256
    bne @cz0
    ldy rz
    lda cosine,y
    bne @cz
@cz0:
    lda #0
@cz:
    sta cz
    rts

; Casts the ray of column colx and fills colp and colt.
cast:
    ldx colx
    lda angle
    clc
    adc col_lo,x
    sta ray
    lda angle+1
    adc col_hi,x
    and #3
    sta ray+1
    jsr direction

    lda rx256
    bne @dx0
    ldy rx
    lda delta_lo,y
    sta dx
    lda delta_hi,y
    sta dx+1
    jmp @dz
@dx0:
    lda delta_lo+256
    sta dx
    lda delta_hi+256
    sta dx+1
@dz:
    lda rz256
    bne @dz0
    ldy rz
    lda delta_lo,y
    sta dz
    lda delta_hi,y
    sta dz+1
    jmp @sides
@dz0:
    lda delta_lo+256
    sta dz
    lda delta_hi+256
    sta dz+1

@sides:
    ; distance to the first boundary each way, and the steps through the map
    lda dx
    sta val
    lda dx+1
    sta val+1
    ldx #1
    ldy #0
    lda px
    cpy negx
    bne @left
    eor #$ff
    jmp @mx
@left:
    ldx #$ff
    ldy #$ff
@mx:
    stx sx
    sty sx+1
    sta m
    jsr mul16
    lda res
    sta sidex
    lda res+1
    sta sidex+1

    lda dz
    sta val
    lda dz+1
    sta val+1
    ldx #64
    ldy #0
    lda pz
    cpy negz
    bne @up
    eor #$ff
    jmp @mz
@up:
    ldx #<-64
    ldy #$ff
@mz:
    stx sz
    sty sz+1
    sta m
    jsr mul16
    lda res
    sta sidez
    lda res+1
    sta sidez+1

    ; mp = map + z * 64 + x
    lda #0
    sta mp
    lda pz+1
    lsr
    ror mp
    lsr
    ror mp
    sta mp+1
    lda mp
    clc
    adc px+1
    sta mp
    lda mp+1
    adc #>map
    sta mp+1

    ldy #0
    sty door
    lda (mp),y
    bpl walk
    and #$7f
    tax
    lda door_vert,x
    beq @across
    lda #1
    sta door
    bne walk
@across:
    lda #2
    sta door

walk:
    lda sidex+1
    cmp sidez+1
    bcc stepx
    bne stepz
    lda sidex
    cmp sidez
    bcs stepz
stepx:
    lda sidex
    sta dist
    clc
    adc dx
    sta sidex
    lda sidex+1
    sta dist+1
    adc dx+1
    sta sidex+1
    clc
    lda mp
    adc sx
    sta mp
    lda mp+1
    adc sx+1
    sta mp+1
    lda (mp),y
    beq empty
    bmi todoor
    ; a wall, met going east or west
    tax
    lda door
    cmp #2
    beq @jamb
    lda wall_ew,x
    jmp @tex
@jamb:
    lda #JAMB_EW
@tex:
    sta u
    lda cz
    sta m
    lda negz
    sta tmp
    lda pz
    ldx negx
    jmp wallhit
empty:
    sty door
    jmp walk
todoor:
    jmp doorcell
stepz:
    lda sidez
    sta dist
    clc
    adc dz
    sta sidez
    lda sidez+1
    sta dist+1
    adc dz+1
    sta sidez+1
    clc
    lda mp
    adc sz
    sta mp
    lda mp+1
    adc sz+1
    sta mp+1
    lda (mp),y
    beq empty
    bmi todoor
    tax
    lda door
    cmp #1
    beq @jamb
    lda wall_ns,x
    jmp @tex
@jamb:
    lda #JAMB_NS
@tex:
    sta u
    lda cx
    sta m
    lda negx
    sta tmp
    lda negz
    eor #1
    tax
    lda px

; A: position along the face, tmp: the ray runs down it, m: its cosine, X: mirror the texture, u: texture.
wallhit:
    sta tmp+1
    stx tmp+2
    lda dist
    sta val
    lda dist+1
    sta val+1
    jsr mul16
    lda tmp
    bne @down
    lda tmp+1
    clc
    adc res
    jmp @at
@down:
    lda tmp+1
    sec
    sbc res
@at:
    lsr
    lsr
    lsr
    lsr
    ldx tmp+2
    beq @straight
    eor #15
@straight:
    ora u

; A: texture and column, dist: distance along the ray.
finish:
    ldx colx
    sta colt,x
    lda dist
    sta val
    lda dist+1
    sta val+1
    lda col_cos,x
    sta m
    jsr mul16
    ; 32nds of a tile
    lda res+1
    cmp #$40
    bcc @near
    lda #$ff
    sta res
    lda #$3f
@near:
    lsr
    ror res
    lsr
    ror res
    lsr
    ror res
    clc
    adc #>height_tab
    sta res+1
    lda res
    sta val
    lda res+1
    sta val+1
    ldy #0
    lda (val),y
    ldx colx
    sta colp,x
    rts

; A door stands in the middle of its cell and slides aside.
doorcell:
    and #$7f
    tax
    lda door_vert,x
    bne @vertical
    ; its plane lies across z
    lda #2
    sta door
    lda dz+1
    lsr
    sta tmp+1
    lda dz
    ror
    sta tmp
    sec
    lda sidez
    sbc tmp
    sta tmp
    lda sidez+1
    sbc tmp+1
    sta tmp+1
    ; before the ray leaves the cell through a side, and not behind the face it came in by
    lda tmp+1
    cmp sidex+1
    bcc @hz1
    bne @missed
    lda tmp
    cmp sidex
    bcs @missed
@hz1:
    jsr behind
    bcc @missed
    lda cx
    sta m
    jsr along
    lda negx
    bne @hzneg
    lda px
    clc
    adc res
    jmp @hzat
@hzneg:
    lda px
    sec
    sbc res
@hzat:
    ldy negz
    jmp @slid
@missed:
    ldy #0
    jmp walk
@vertical:
    lda #1
    sta door
    lda dx+1
    lsr
    sta tmp+1
    lda dx
    ror
    sta tmp
    sec
    lda sidex
    sbc tmp
    sta tmp
    lda sidex+1
    sbc tmp+1
    sta tmp+1
    lda tmp+1
    cmp sidez+1
    bcc @vx1
    bne @missed
    lda tmp
    cmp sidez
    bcs @missed
@vx1:
    jsr behind
    bcc @missed
    lda cz
    sta m
    jsr along
    lda negz
    bne @vneg
    lda pz
    clc
    adc res
    jmp @vat
@vneg:
    lda pz
    sec
    sbc res
@vat:
    pha
    lda negx
    eor #1
    tay
    pla
@slid:
    ; A: place along the door, Y: mirror it
    sec
    sbc dooropen,x
    bcc @missed
    lsr
    lsr
    lsr
    lsr
    cpy #0
    beq @straight
    eor #15
@straight:
    ora door_tex,x
    pha
    lda tmp
    sta dist
    lda tmp+1
    sta dist+1
    pla
    jmp finish

; Carry set if the plane at tmp is not behind the face at dist.
behind:
    lda tmp+1
    cmp dist+1
    bne @done
    lda tmp
    cmp dist
@done:
    rts

; res = tmp * m / 256, keeping tmp, tmp+1 and X.
along:
    lda tmp
    sta val
    lda tmp+1
    sta val+1
    jmp mul16

paint:
    ; point the jump tables at the back screen
    lda back
    bne @one
    lda #<paint0_lo
    sta getlo+1
    lda #>paint0_lo
    sta getlo+2
    lda #<paint0_hi
    sta gethi+1
    lda #>paint0_hi
    sta gethi+2
    lda #0
    beq @go
@one:
    lda #<paint1_lo
    sta getlo+1
    lda #>paint1_lo
    sta getlo+2
    lda #<paint1_hi
    sta gethi+1
    lda #>paint1_hi
    sta gethi+2
    lda #40
@go:
    sta tmp             ; 0 or 40: where this screen's memory of columns lies
    ldx #39
column:
    txa
    clc
    adc tmp
    tay
    lda flags
    and #1
    bne @paint
    lda colp,x
    cmp oldp,y
    bne @paint
    lda colt,x
    cmp oldt,y
    beq skip
@paint:
    lda colt,x
    sta oldt,y
    lda colp,x
    sta oldp,y
    tay
getlo:
    lda paint0_lo,y
    sta call+1
gethi:
    lda paint0_hi,y
    sta call+2
    ldy colt,x
call:
    jsr $ffff
skip:
    dex
    bpl column
    rts

; Is the tile at (A = x, Y = z) closed to the player? Carry set if so.
solid:
    sta mp
    sty tmp
    tya
    lsr
    lsr
    clc
    adc #>map
    sta mp+1
    tya
    and #3
    lsr
    ror
    ror
    ora mp
    sta mp
    ldy #0
    lda (mp),y
    beq @open
    bpl @shut
    and #$7f
    tay
    lda dooropen,y
    cmp #PASSABLE
    bcs @open
@shut:
    sec
    rts
@open:
    clc
    rts

; Carry set if a player at (nx, nz) would stand in something.
blocked:
    ldx #3
@corner:
    lda nx
    clc
    adc cornerxl,x
    lda nx+1
    adc cornerxh,x
    pha
    lda nz
    clc
    adc cornerzl,x
    lda nz+1
    adc cornerzh,x
    tay
    pla
    jsr solid
    bcs @done
    dex
    bpl @corner
    clc
@done:
    rts
cornerxl: .byte <-RADIUS, RADIUS, <-RADIUS, RADIUS
cornerxh: .byte >-RADIUS, 0, >-RADIUS, 0
cornerzl: .byte <-RADIUS, <-RADIUS, RADIUS, RADIUS
cornerzh: .byte >-RADIUS, >-RADIUS, 0, 0

input:
    lda $dc00
    eor #$ff
    sta u
    and #4
    beq @noleft
    ldx steps
    beq @noleft
@l:
    lda angle
    sec
    sbc #TURN
    sta angle
    lda angle+1
    sbc #0
    and #3
    sta angle+1
    dex
    bne @l
@noleft:
    lda u
    and #8
    beq @noright
    ldx steps
    beq @noright
@r:
    lda angle
    clc
    adc #TURN
    sta angle
    lda angle+1
    adc #0
    and #3
    sta angle+1
    dex
    bne @r
@noright:
    lda u
    and #16
    beq @released
    lda fire
    bne @held
    jsr use
    lda #1
@released:
    sta fire
@held:
    lda u
    and #3
    beq @done
    ; one 50th at a time, so that nothing is walked through
    ldx steps
    beq @done
@move:
    txa
    pha
    jsr move
    pla
    tax
    dex
    bne @move
@done:
    rts

; cx, cz, negx, negz of the way the player looks.
looking:
    lda angle
    sta ray
    lda angle+1
    sta ray+1
    jmp direction

move:
    jsr looking
    lda u
    and #2              ; backwards
    beq @ahead
    lda negx
    eor #1
    sta negx
    lda negz
    eor #1
    sta negz
@ahead:
    lda #WALK
    sta m
    lda cx
    jsr mul8
    lda prod+1
    sta dist
    lda cz
    jsr mul8
    lda prod+1
    sta dist+1
    ; along x
    lda pz
    sta nz
    lda pz+1
    sta nz+1
    lda negx
    bne @west
    lda px
    clc
    adc dist
    sta nx
    lda px+1
    adc #0
    jmp @tryx
@west:
    lda px
    sec
    sbc dist
    sta nx
    lda px+1
    sbc #0
@tryx:
    sta nx+1
    jsr blocked
    bcs @z
    lda nx
    sta px
    lda nx+1
    sta px+1
@z:
    lda px
    sta nx
    lda px+1
    sta nx+1
    lda negz
    bne @north
    lda pz
    clc
    adc dist+1
    sta nz
    lda pz+1
    adc #0
    jmp @tryz
@north:
    lda pz
    sec
    sbc dist+1
    sta nz
    lda pz+1
    sbc #0
@tryz:
    sta nz+1
    jsr blocked
    bcs @done
    lda nz
    sta pz
    lda nz+1
    sta pz+1
@done:
    rts

; Opens the first door up to a tile and a half ahead.
use:
    jsr looking
    lda cx
    lsr
    sta dist            ; half a tile along x and z
    lda cz
    lsr
    sta dist+1
    lda px
    sta nx
    lda px+1
    sta nx+1
    lda pz
    sta nz
    lda pz+1
    sta nz+1
    lda #3
    sta m
@probe:
    lda negx
    bne @west
    lda nx
    clc
    adc dist
    sta nx
    lda nx+1
    adc #0
    jmp @x
@west:
    lda nx
    sec
    sbc dist
    sta nx
    lda nx+1
    sbc #0
@x:
    sta nx+1
    lda negz
    bne @north
    lda nz
    clc
    adc dist+1
    sta nz
    lda nz+1
    adc #0
    jmp @z
@north:
    lda nz
    sec
    sbc dist+1
    sta nz
    lda nz+1
    sbc #0
@z:
    sta nz+1
    ldy nz+1
    lda nx+1
    jsr solid           ; leaves mp at the tile
    ldy #0
    lda (mp),y
    bmi @found
    bne @done           ; a wall
    dec m
    bne @probe
@done:
    rts
@found:
    and #$7f
    tax
    lda #1
    sta doorstate,x
    rts

doors:
    lda steps
    beq @done
    asl
    sta tmp+1
    asl
    clc
    adc tmp+1
    sta tmp+1           ; six for each 50th
    ldx #DOORS-1
@door:
    lda doorstate,x
    beq @next
    cmp #1
    bne @notopening
    lda dooropen,x
    clc
    adc tmp+1
    bcc @store
    lda #2
    sta doorstate,x
    lda #214            ; a little over four seconds
    sta doortime,x
    lda #255
@store:
    sta dooropen,x
    jmp @next
@notopening:
    cmp #2
    bne @closing
    lda doortime,x
    sec
    sbc steps
    bcs @wait
    lda #0
@wait:
    sta doortime,x
    bne @next
    jsr near
    bcs @next
    lda #3
    sta doorstate,x
    bne @next
@closing:
    jsr near
    bcc @close
    lda #1
    sta doorstate,x
    bne @next
@close:
    lda dooropen,x
    sec
    sbc tmp+1
    bcs @keep
    lda #0
    sta doorstate,x
@keep:
    sta dooropen,x
@next:
    dex
    bpl @door
@done:
    rts

; Carry set if the player is within three quarters of a tile of door X, both ways.
near:
    lda px
    sec
    sbc #128
    sta tmp+2
    lda px+1
    sbc door_x,x
    jsr @within
    bcc @far
    lda pz
    sec
    sbc #128
    sta tmp+2
    lda pz+1
    sbc door_z,x
@within:
    ; A:tmp+2 is the signed distance to the middle of the door
    cmp #0
    bne @minus
    lda tmp+2
    cmp #192
    bcc @yes
@far:
    clc
    rts
@minus:
    cmp #$ff
    bne @far
    lda tmp+2
    cmp #65
    bcc @far
@yes:
    sec
    rts
