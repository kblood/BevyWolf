; A 1351 mouse in port 1 beside the joystick in port 2, and the keyboard. Read in the raster interrupt, once in every
; 50th of a second: the mouse counts round in 64 steps, so a longer wait could read a move as one the other way. The
; way of reading the 1351 follows Bevy Retro's c64/run/input.
;
; Port A is left an input but for bits 6 and 7. They choose the port whose pots the sound chip measures, and stand on
; port 1 from one interrupt to the next, as the chip needs time with its choice. Bit 7 low is also keyboard column 7,
; where the space bar shares a line with the mouse's left button; the buttons are read with no column drawn low.
;
; The keys that walk are read right after the pots, with bits 6 and 7 back on port 1 some 300 cycles later: the chip
; then has the rest of the 50th for its choice. Columns 0 to 2 are the joystick's lines too, so they are outputs only
; while they are read. A stick that is pushed draws a column itself: the keys that show with no column drawn are
; taken out of every other reading, or the wrong key would be seen.

POT1     = $40          ; $DC00: measure port 1; column 7 drawn
NOCOLUMN = $c0          ; no column drawn, for a moment

.segment "BSS"
mouse_dx:     .res 2    ; way gone since the program last took it, right and up
mouse_dy:     .res 2
mouse_old:    .res 2    ; the counters as they were last believed
mouse_new:    .res 1
mouse_settle: .res 1    ; readings still to be thrown away
buttons:      .res 1    ; held: 16 left, 1 right
spacekey:     .res 1
unseen:       .res 1    ; the rows that count: those that were quiet with no column drawn
ddr_was:      .res 1
keycol:       .res 5    ; the keys held in columns 0, 1, 2, 6 and 7, a set bit each
space_was:    .res 1
right_was:    .res 1
; with bit 3 of flags set these stand in for the chips, for the checks on the PC, which then write keycol themselves
fake_potx:    .res 1
fake_poty:    .res 1
fake_buttons: .res 1
fake_space:   .res 1

.segment "LOADER"        ; run once, at start
input_reset:
    lda #$c0
    sta $dc02
    lda #0
    sta $dc03
    ldx #mouse_end - mouse_dx - 1
@zero:
    sta mouse_dx,x
    dex
    bpl @zero
    lda #2
    sta mouse_settle
    lda #POT1
    sta $dc00
    rts
mouse_end = fake_space + 1

.code

; From the interrupt. Keeps nothing.
input_poll:
    lda flags
    and #8
    beq @real
    lda fake_potx
    ldx fake_poty
    jmp @have
@real:
    lda $d419
    ldx $d41a
@have:
    ldy mouse_settle
    beq @count
    dec mouse_settle
    sta mouse_old
    stx mouse_old+1
    jmp @buttons
@count:
    stx mouse_new       ; kept while the first counter is counted
    ldx #0
    jsr moved
    lda mouse_new
    ldx #1
    jsr moved
@buttons:
    lda flags
    and #8
    beq @chips
    lda fake_buttons
    sta buttons
    lda fake_space
    sta spacekey
    rts
@chips:
    lda #NOCOLUMN
    sta $dc00
    jsr stable
    pha
    eor #$ff
    sta unseen
    pla
    and #$11
    sta buttons
    lda $dc02
    sta ddr_was
    ldx #2
@column:
    lda ddr_was
    ora column_line,x
    sta $dc02
    jsr held_keys
    dex
    bpl @column
    lda ddr_was
    sta $dc02
    ldx #3
    lda #$80            ; column 6, for the right shift
    sta $dc00
    jsr held_keys
    inx
    lda #POT1
    sta $dc00
    jsr held_keys
    tax
    and #$80            ; Run/Stop shares the column
    sta stopkey
    txa
    and #$10            ; not with the left button, which is this row
    sta spacekey
    rts
column_line: .byte 1, 2, 4

; X: which of keycol. The keys of the column that is drawn now, in A too.
held_keys:
    jsr stable
    and unseen
    sta keycol,x
    rts

.segment "CODETOP"       ; there is no room left below the squares
; The keys 1 to 4 into numkey, once a picture.
read_keys:
    lda flags
    and #8              ; the checks write numkey themselves
    bne @leave
    lda keycol+1
    ldx #3
    jsr digit
    beq @more
@leave:
    rts                 ; 3 or 4 already
@more:
    lda keycol+4
    ldx #1
digit:                  ; X for the key in row 0, X+1 for that in row 3
    ldy #0
    lsr
    bcc @other
    pha
    txa
    tay
    pla
@other:
    and #4              ; row 3, two further on
    beq @none
    inx
    txa
    tay
@none:
    sty numkey
    tya
    rts

.code
; The keys that walk, into u as if they were the stick: W A S D and the cursor keys. pace: twice as far with either
; shift, but not with a cursor key, where shift is what turns it about.
walk_keys:
    lda #WALK
    sta pace
    lda keycol+1
    and #$80
    sta tmp
    lda keycol+3
    and #$10
    ora tmp
    sta tmp             ; a shift
    beq @walking
    lda keycol
    and #$84
    bne @walking
    lda keycol+1
    and #$22            ; W or S
    beq @walking
    asl pace
@walking:
    lda keycol+1
    and #$20            ; S
    lsr
    lsr
    lsr
    lsr
    ora u
    sta u
    lda keycol+1
    and #$02            ; W
    lsr
    ora u
    sta u
    lda keycol+2
    and #$04            ; D
    asl
    ora u
    sta u
    lda keycol+1
    and #$04            ; A
    ora u
    sta u
    lda keycol
    and #$04            ; cursor right, or with shift left
    ldx tmp
    bne :+
    asl
:   ora u
    sta u
    lda keycol
    bpl @done
    lda #1              ; cursor down, or with shift up
    ldx tmp
    bne :+
    asl
:   ora u
    sta u
@done:
    rts

stable:
    lda $dc01
    cmp $dc01
    bne stable
    eor #$ff
    rts

; A: a counter as it is now, X: which. The 1351 counts in bits 1 to 6 and bit 0 is noise: the way since the last
; reading is the difference modulo 128, halved. A step of one up or down is noise and is not believed.
moved:
    sta tmp_irq
    sec
    sbc mouse_old,x
    and #$7f
    cmp #$40
    bcs @back
    lsr
    beq @done
    bne @keep
@back:
    ora #$c0
    cmp #$ff
    beq @done
    sec
    ror
@keep:
    tay
    lda tmp_irq
    sta mouse_old,x
    txa
    asl
    tax
    tya
    bpl @up
    dec mouse_dx+1,x
@up:
    clc
    adc mouse_dx,x
    sta mouse_dx,x
    bcc @done
    inc mouse_dx+1,x
@done:
    rts

.segment "BSS"
tmp_irq: .res 1
.code
