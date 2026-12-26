; What is in the way.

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
    lda wantdoor
    bne @shut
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
