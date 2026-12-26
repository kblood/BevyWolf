; Moves the blocks of the file to where they are used. Each lies below its place, so they are moved the highest
; first, each from its end.

.macro block name
    .import .ident(.concat("__", name, "_LOAD__")), .ident(.concat("__", name, "_RUN__")), .ident(.concat("__", name, "_SIZE__"))
    .word .ident(.concat("__", name, "_LOAD__")), .ident(.concat("__", name, "_RUN__")), .ident(.concat("__", name, "_SIZE__"))
.endmacro

.code
blocks:
    block "CODELOW"     ; first: below the file, so nothing of the file is in its way, and it is out of it
    block "CODETOP"
    block "PICS3"
    block "DRAW"
    block "HEIGHTS"
    block "MAP"
    block "PICS2"
    block "CODEHI"
    block "PAINT"
    block "TEXTURES"
    block "REUINIT"
    block "HUDBMP"
    block "HUDDATA"
    block "PICS1"
    block "SPRDATA"
BLOCKS = (* - blocks) / 6

; The code must end below the tables that are made at start.
.import __TABLES_LOAD__, __TABLES_SIZE__
.assert __TABLES_LOAD__ + __TABLES_SIZE__ <= $3800, lderror, "code and tables have grown into the squares"

relocate:
    lda #$34            ; RAM everywhere
    sta $01
    ldx #0
@block:
    txa
    pha
    ; val: from, res: to, tmp: size
    lda blocks,x
    sta val
    lda blocks+1,x
    clc
    adc blocks+5,x      ; whole pages
    sta val+1
    lda blocks+2,x
    sta res
    lda blocks+3,x
    clc
    adc blocks+5,x
    sta res+1
    lda blocks+5,x
    sta tmp+1
    ldy blocks+4,x
    beq @pages
@rest:
    dey
    lda (val),y
    sta (res),y
    cpy #0
    bne @rest
@pages:
    lda tmp+1
    beq @next
    dec tmp+1
    dec val+1
    dec res+1
    ldy #0
@page:
    dey
    lda (val),y
    sta (res),y
    cpy #0
    bne @page
    beq @pages
@next:
    pla
    clc
    adc #6
    tax
    cpx #BLOCKS * 6
    bne @block
    lda #$35
    sta $01
    rts

; The textures' upper nibbles.
shift_textures:
    lda #0
    sta val
    sta res
    lda #>texlo
    sta val+1
    lda #>texhi
    sta res+1
    ldx #16
    ldy #0
@byte:
    lda (val),y
    asl
    asl
    asl
    asl
    sta (res),y
    iny
    bne @byte
    inc val+1
    inc res+1
    dex
    bne @byte
    rts
