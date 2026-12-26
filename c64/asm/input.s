; A 1351 mouse in port 1 beside the joystick in port 2, and the space bar. Read in the raster interrupt, once in every
; 50th of a second: the mouse counts round in 64 steps, so a longer wait could read a move as one the other way. The
; way of reading the 1351 follows Bevy Retro's c64/run/input.
;
; Port A is left an input but for bits 6 and 7. They choose the port whose pots the sound chip measures, and stand on
; port 1 from one interrupt to the next, as the chip needs time with its choice. Bit 7 low is also keyboard column 7,
; where the space bar shares a line with the mouse's left button; the buttons are read with no column drawn low.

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
space_was:    .res 1
right_was:    .res 1
; with bit 3 of flags set these stand in for the chips, for the checks on the PC
fake_potx:    .res 1
fake_poty:    .res 1
fake_buttons: .res 1
fake_space:   .res 1

.code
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
    and #$11
    sta buttons
    lda #POT1
    sta $dc00
    jsr stable
    tax
    and #$80            ; Run/Stop shares the column
    sta stopkey
    txa
    and #$10
    sta spacekey
    lda buttons
    and #$10
    beq @done
    lda #0              ; the left button, not the space bar
    sta spacekey
@done:
    rts

; The keys 1 to 4 into numkey, once a picture: in the interrupt, fifty times a second, it would be felt.
read_keys:
    lda flags
    and #8              ; the checks write numkey themselves
    bne @done
    sei
    lda $dc02           ; column 1, for the keys 3 and 4: its line driven low for a moment
    ora #2
    sta $dc02
    lda #NOCOLUMN
    sta $dc00
    jsr stable
    ldx #3
    jsr digit
    lda $dc02           ; only our own line back: whatever else was set meanwhile stays
    and #$fd
    sta $dc02
    lda #POT1
    sta $dc00
    jsr stable
    ldx numkey          ; 3 or 4 already
    bne :+
    ldx #1
    jsr digit
:   cli
@done:
    rts

; A: the rows of a column, X: 1 for column 7, 3 for column 1. numkey: X for the key in row 0, X+1 for that in row 3.
; The right button, in port 1, pulls on row 0.
digit:
    ldy #0
    sty numkey
    lsr
    bcc @other
    pha
    lda buttons
    lsr
    pla
    bcs @other
    stx numkey
@other:
    and #4              ; row 3, two further on
    beq @none
    inx
    stx numkey
@none:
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
