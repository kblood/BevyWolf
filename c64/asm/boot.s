; Moves the blocks of the program to where they are used. Each lies below its place, so they are moved the highest
; first, each from its end.

.macro block name
    .import .ident(.concat("__", name, "_LOAD__")), .ident(.concat("__", name, "_RUN__")), .ident(.concat("__", name, "_SIZE__"))
    .word .ident(.concat("__", name, "_LOAD__")), .ident(.concat("__", name, "_RUN__")), .ident(.concat("__", name, "_SIZE__"))
.endmacro

.code
blocks:
    block "CODELOW"     ; first: below the program, so nothing of the program is in its way, and it is out of it
    block "CODETOP"
    block "DRAW"
    block "HEIGHTS"
    block "CODEHI"
    block "PAINT"
    block "BARCODE"     ; last: it goes to where the file still lay
BLOCKS = (* - blocks) / 6

; The code must end below the tables that are made at start.
.import __TABLES_LOAD__, __TABLES_SIZE__
.assert __TABLES_LOAD__ + __TABLES_SIZE__ <= $3800, lderror, "code and tables have grown into the squares"

; The code that has a bank of the cartridge to itself.
.import __XSND_LOAD__, __XSND_RUN__, __XSND_SIZE__, __XHELP_LOAD__, __XHELP_SIZE__
.import __XHELP_RUN__
extras:
    lda #EXTRA_BANK
    rom_in
    ldx #>(__XSND_SIZE__ + 255)
    ldy #0
@sound:
    lda __XSND_LOAD__,y
    sta __XSND_RUN__,y
    iny
    bne @sound
    inc @sound+2
    inc @sound+5
    dex
    bne @sound
    ldy #<__XHELP_SIZE__
@helpers:
    lda __XHELP_LOAD__-1,y
    sta __XHELP_RUN__-1,y
    dey
    bne @helpers
    rom_out
    rts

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
