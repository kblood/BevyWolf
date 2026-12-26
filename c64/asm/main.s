; BevyWolf on a stock PAL C64: walls and doors of floor 1.
;
; The screen is a high resolution bitmap that never changes: the upper four lines of every cell are set
; bits, the lower four clear. A byte of screen memory therefore colours two blocks of 8 by 4 dots, and a
; picture is 800 bytes. Two screen memories take turns. One ray is cast for each of the 40 columns, and
; an unrolled painter for the wall's height writes the column, ceiling and floor included.

.include "data.inc"
.include "painters.inc"
.macpack longbranch

.segment "LOADADDR"
    .word $0801

SCREEN0 = $4000
BITMAP  = $6000
texhi   = $8000         ; made at start from texlo
RADIUS  = 64            ; the player's half width, 256 to the tile
PASSABLE = 210          ; a door this far open may be walked through
VIEW_END  = 211         ; the first raster line under the view
VIEW_NEAR = 48          ; and one a little above it
TURN    = 7             ; 1024 to the turn, for each 50th of a second
WALK    = 14            ; 256 to the tile, for each 50th of a second

; Kept at a fixed place for the checks on the PC. (flags 8: input.s; 16: nothing is drawn over the walls)
px       = $0340
pz       = $0342
angle    = $0344
flags    = $0346        ; 1: paint every column, 2: turn by itself, 4: the world stands still (for the checks)
pictures = $0348
castsum  = $034a        ; cycles, four bytes
paintsum = $034e
shown    = $0352        ; which screen memory is in view
doorstate = $0700       ; 0 shut, 1 opening, 2 open, 3 closing
dooropen  = $0740
doortime  = $0780
colp      = $07c0       ; painter for every column
colt      = $06a0       ; texture number * 16 + column
keylo     = $0360       ; the face each column met, 40 each
keyhi     = $0388
zbuf      = $03b0       ; how far off it is, 16 to the tile
oldp      = $0600       ; what each screen memory holds, 40 each
oldt      = $0650
; what the walls were last cast for: place and view, the doors, and the wall on the move
castfor   = $06c8       ; 6 bytes
castpush  = $06ce       ; 5: what the caster reads of the moving wall
castdoors = $06d3       ; DOORS

.zeropage
frames:  .res 1
pending: .res 1
next:    .res 1         ; value of $d018 for the flip
back:    .res 1         ; 0 or 1
last:    .res 1
steps:   .res 1         ; 50ths of a second since the last picture
ticks:   .res 1         ; the same for doors, walls and actors: 0 when the world stands still
colx:    .res 1
ray:     .res 2
sidex:   .res 2
sidez:   .res 2
sx:      .res 2
sz:      .res 2
mp:      .res 2
dist:    .res 2
negx:    .res 1         ; these eight are what a ray is, and lie together: see reu.s
negz:    .res 1
cx:      .res 1         ; |cos| and |sin| of the ray, 256 is one
cz:      .res 1
dx:      .res 2
dz:      .res 2
rx:      .res 1
rz:      .res 1
rx256:   .res 1         ; the table index is 256
rz256:   .res 1
door:    .res 1         ; the cell just left holds a door: 1 across x, 2 across z
m:       .res 1
a1:      .res 1
prod:    .res 2
val:     .res 2
res:     .res 2
u:       .res 1
tmp:     .res 4
wantdoor: .res 1
pace:     .res 1
backwards: .res 1
farway:   .res 1
nx:      .res 2
nz:      .res 2
now:     .res 4
stamp:   .res 4
shift:   .res 1         ; how far the face of a moving wall has slid its picture
face:    .res 1         ; which side of its cell was met
ahit:    .res 1         ; a moving wall: the cell's solid part, lowest and highest
atop:    .res 1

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

    lda #$0b
    sta $d011           ; dark while things are moved and an REU is filled
    jsr relocate
    jsr make_squares    ; after relocate: the file lay where the tables go
    jsr reu_init        ; before the upper nibbles are made: they go where it is
    jsr shift_textures

    ; the bitmap of the view, and empty screens
    lda #<BITMAP
    sta mp
    lda #>BITMAP
    sta mp+1
    ldx #25             ; 20 character rows of view, 6400 bytes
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

    lda #$ff
    sta castfor+1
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
    sta shown
    sta shift
    sta wantdoor
    jsr push_reset
    lda #1
    sta back

    jsr input_reset
    jsr player_reset
    jsr hud_reset
    jsr gun_reset
    lda #0
    sta aimed           ; the column code is as assembled: it writes to the first screen
    jsr things_reset
    jsr actors_reset
    lda $d012
    sta seed
    lda #$a5
    sta seed+1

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
    lda #VIEW_END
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
    sta ticks
    lda flags
    and #4
    beq @moves
    lda #0
    sta ticks
@moves:
    lda health
    bne @alive
    jsr lying_dead
    jmp @told
@alive:
    jsr input
    jsr mouse
    jsr use_keys
    jsr gun
    jsr doors
    jsr pushing
    jsr actors_update
@told:
    jsr hud_update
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
    ; Every second column, then those between: where both neighbours met the same face, the column between
    ; is halfway between them and needs no ray.
    jsr reu_region
    jsr view_same       ; the columns, keys and distances of the last picture still hold
    jcs cast_done
    jsr reu_rays
    lda #39
    sta colx
    jsr cast
    lda #38
    sta colx
@cast:
    jsr cast
    dec colx
    dec colx
    bpl @cast
    lda #37
    sta colx
@fill:
    ldx colx
    lda keylo-1,x
    cmp keylo+1,x
    bne @ray
    lda keyhi-1,x
    cmp keyhi+1,x
    bne @ray
    lda colp-1,x
    clc
    adc colp+1,x
    lsr
    sta colp,x
    lda colt-1,x
    and #15
    sta tmp
    lda colt+1,x
    and #15
    sec                 ; round up
    adc tmp
    lsr
    sta tmp
    lda colt-1,x
    and #$f0
    ora tmp
    sta colt,x
    lda zbuf-1,x
    clc
    adc zbuf+1,x
    ror
    sta zbuf,x
    lda keylo-1,x
    sta keylo,x
    lda keyhi-1,x
    sta keyhi,x
    jmp @filled
@ray:
    jsr cast
@filled:
    dec colx
    dec colx
    bpl @fill
cast_done:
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
    jsr find_visible
    lda flags
    and #16             ; the checks compare the walls alone
    bne @bare
    jsr draw_things
@bare:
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
    ; Shown at once if the beam is outside the view: below it, the status bar's part of both screens is alike.
    ; Else the interrupt does it when the view has been drawn.
    sei
    lda $d011
    bmi @flip           ; line 256 and on
    lda $d012
    cmp #VIEW_END
    bcs @flip
    cmp #VIEW_NEAR
    bcc @flip
    lda #1
    sta pending
    bne @flipped
@flip:
    lda next
    sta $d018
@flipped:
    cli
    inc pictures
    bne @loop
    inc pictures+1
@loop:
    jmp main

; Carry set if the walls look as they did when they were last cast; if not, takes note of how they are now.
view_same:
    ldy #0              ; counts what differs
    ldx #5
@place:
    lda px,x
    cmp castfor,x
    beq :+
    sta castfor,x
    iny
:   dex
    bpl @place
    ; What pushing has made of the moving wall, not how far it has gone: a change between the two would
    ; otherwise be taken note of and never cast.
.macro note now, at
    lda now
    cmp castpush + at
    beq :+
    sta castpush + at
    iny
:
.endmacro
    note push_on, 0
    note push_lo, 1
    note push_lo+1, 2
    note push_one, 3
    note push_one+1, 4
    ldx #DOORS - 1
@door:
    lda dooropen,x
    cmp castdoors,x
    beq :+
    sta castdoors,x
    iny
:   dex
    bpl @door
    cpy #1
    bcs @changed
    sec
    rts
@changed:
    clc
    rts

irq:
    pha
    txa
    pha
    tya
    pha
    lda $01
    pha
    lda #$35
    sta $01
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
    jsr input_poll
    pla
    sta $01
    pla
    tay
    pla
    tax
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

.include "math.s"
.include "cast.s"
.include "paint.s"
.include "world.s"
.include "player.s"
.include "doors.s"
.include "life.s"
.include "boot.s"
.include "push.s"
.include "hud.s"
.include "gun.s"
.include "things.s"
.include "actors.s"
.include "input.s"
.include "reu.s"
