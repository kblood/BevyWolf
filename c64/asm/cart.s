; The first bank of the cartridge. A Magic Desk or GMod2 cartridge shows one bank of 8 KB at $8000, chosen at $DE00,
; while the KERNAL and BASIC are in; with $01 = $35, as the program runs, the RAM below is seen instead.
; The banks: 0 this, 1 the loader, 2 to 5 the program, 6 code that goes elsewhere, 7 the front end, from 8 on the data (convert/src/rom.rs).

OVL_BANK   = 1
IMAGE_BANK = 2
EXTRA_BANK = 6          ; code that is copied to the RAM no file reaches
OVERLAY_BANK = 7        ; the front end, copied over the painters while it runs
BANKREG    = $de00

.import __FILE_START__, __FILE_LAST__, __STUB_LOAD__, __STUB_RUN__, __STUB_SIZE__

IMAGE_PAGES = >(__FILE_LAST__ - __FILE_START__ + 255)

.segment "BOOT"
    .word coldstart
    .word coldstart
    .byte $c3, $c2, $cd, $38, $30       ; "CBM80": the KERNAL starts here
coldstart:
    sei
    cld
    ldx #$ff
    txs
    stx $d016           ; the video chip's reset bit off, as the KERNAL would have it soon
    jsr $fda3           ; IOINIT: the CIAs, the processor port, the sound silent
    jsr $fd15           ; RESTOR: the vectors at $0314
    lda #4              ; where the screen is, for CINT to clear: nobody has said so yet, and it would clear anything,
    sta $0288           ; the vectors the disk is spoken to by included
    jsr $ff5b           ; CINT: the video chip
    sei
    ldx #0
@copy:
    lda __STUB_LOAD__,x
    sta __STUB_RUN__,x
    inx
    cpx #<__STUB_SIZE__
    bne @copy
    jmp stub

; From RAM: the program out of its banks to where it is loaded.
.segment "STUB"
stub:
    lda #IMAGE_BANK
    sta BANKREG
    sta stub_bank
    ldx #IMAGE_PAGES
stub_page:
    ldy #0
stub_from:
    lda $8000,y
stub_to:
    sta __FILE_START__,y
    iny
    bne stub_from
    inc stub_to+2
    inc stub_from+2
    lda stub_from+2
    cmp #$a0
    bne stub_same
    lda #$80
    sta stub_from+2
    inc stub_bank
    lda stub_bank
    sta BANKREG
stub_same:
    dex
    bne stub_page
    jmp start
stub_bank: .byte 0

; The bank in A and everything that hides the RAM under it: until rom_out, $8000 reads the cartridge.
.macro rom_in
    sta rombank
    sta BANKREG
    lda #$37
    sta $01
.endmacro
.macro rom_out
    lda #$35
    sta $01
.endmacro
