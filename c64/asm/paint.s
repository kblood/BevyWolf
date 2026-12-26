; The painter of walls, ceiling and floor.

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
