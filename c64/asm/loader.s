; Loads floor `floor` from the cartridge. This code is copied into the bitmap for the while and may use it, the two
; screens before it and the rest of the bitmap: all of that is made afresh afterwards. Interrupts are off.

.import __OVL_START__, __OVL_LAST__

SCRATCH   = $4000       ; the two screens
SET_PAGES = SCRATCH             ; 16 to a set
SET_SLOT  = SCRATCH + $200      ; 64 to a set
PAGE_LIST = SCRATCH + $800      ; the wall page in the cartridge's library of each page of the floor
BUILD     = $7000       ; where a set of textures is put together

RECORD_HEADER = 1
RECORD_MAP    = 2
RECORDS       = 31

.segment "LOADER"
loader:
    lda #0
    sta reuon           ; the pictures are read from the cartridge while the REU is filled
    ; where the floor begins: three bytes for each at the start of the data
    lda floor
    asl
    adc floor           ; fewer than 85 floors
    sta src
    lda #0
    sta src+1
    lda #DATA_BANK
    sta from_bank
    lda src+1
    ora #$80
    sta src+1
    jsr next_byte
    pha
    jsr next_byte
    pha
    jsr next_byte
    sta src+1
    pla
    sta src
    pla
    sta from_bank

@record:
    jsr next_byte
    cmp #0
    beq @done
    sta record
    jsr next_byte
    sta count
    jsr next_byte
    sta count+1
    ldx record
    lda dest_lo-1,x
    sta mp
    lda dest_hi-1,x
    sta mp+1
    cpx #RECORD_MAP
    beq @map
    ; as they are
@copy:
    lda count
    ora count+1
    beq @record
    jsr next_byte
    ldy #0
    sta (mp),y
    inc mp
    bne :+
    inc mp+1
:   lda count
    bne :+
    dec count+1
:   dec count
    jmp @copy
@map:
    jsr unpack_map
    jmp @record
@done:
    jsr plain_textures
    jsr shift_textures
    lda reu_known
    bne @known
    jsr reu_find
@known:
    lda reu_there
    beq @bar
    ldx floor
    inx
    cpx reu_holds       ; after a death the REU still has this floor
    beq @bar
    stx reu_holds
    jsr reu_fill
@bar:
    ; the status bar
    lda #BARMAP_BANK
    sta from_bank
    lda #<BARMAP_AT
    sta src
    lda #>BARMAP_AT
    sta src+1
    lda #<(BITMAP + 20 * 320)
    sta mp
    lda #>(BITMAP + 20 * 320)
    sta mp+1
    lda #<1600
    sta count
    lda #>1600
    sta count+1
@bitmap:
    jsr next_byte
    ldy #0
    sta (mp),y
    inc mp
    bne :+
    inc mp+1
:   lda count
    bne :+
    dec count+1
:   dec count
    lda count
    ora count+1
    bne @bitmap
    lda reu_there
    sta reuon
    rts

; The next byte of the data, in A. Keeps Y.
next_byte:
    lda from_bank
    rom_in
    sty saved_y
    ldy #0
    lda (src),y
    ldy saved_y
    pha
    rom_out
    inc src
    bne @done
    inc src+1
    lda src+1
    cmp #$a0
    bne @done
    lda #$80
    sta src+1
    inc from_bank
@done:
    pla
    rts

; The map, 4096 cells: a byte below 128 says that so many and one more follow as they are; from 128 on, that the next
; byte comes that many less 125 times.
unpack_map:
    lda #<map
    sta mp
    lda #>map
    sta mp+1
@next:
    jsr next_byte
    tax
    bmi @run
    inx
    stx tmp
@plain:
    jsr next_byte
    jsr @put
    dec tmp
    bne @plain
    beq @more
@run:
    sec
    sbc #125
    sta tmp
    jsr next_byte
    sta tmp+1
@same:
    lda tmp+1
    jsr @put
    dec tmp
    bne @same
@more:
    lda mp+1
    cmp #>(map + 4096)
    bcc @next
    rts
@put:
    ldy #0
    sta (mp),y
    inc mp
    bne :+
    inc mp+1
:   rts

; The sixteen textures of the machine without a REU: the floor's most used pages, a row of each in every page of texlo.
plain_textures:
    lda #0
    sta slot_number
@slot:
    ldx slot_number
    cpx lv_pages
    bcs @done
    lda PAGE_LIST,x
    ldy #>texlo
    jsr expand_page
    inc slot_number
    lda slot_number
    cmp #16
    bne @slot
@done:
    rts

; Wall page A of the library to slot slot_number of the sixteen textures at page Y: 16 rows, a page apart, of 16 dots,
; one to a byte. The library holds two to a byte, 128 bytes to a page.
expand_page:
    sty to+1
    sta tmp
    lda slot_number
    asl
    asl
    asl
    asl
    sta to
    ; 64 pages to a bank
    lda tmp
    and #63
    lsr
    ora #$80
    sta from+1
    lda #0
    ror
    sta from
    lda tmp
    lsr
    lsr
    lsr
    lsr
    lsr
    lsr
    clc
    adc #WALLS_BANK
    rom_in
    lda #16
    sta row_number
@row:
    ldx #0              ; along the row of eight
    ldy #0              ; along the row of sixteen
@pair:
    sty tmp
    txa
    tay
    lda (from),y
    ldy tmp
    pha
    lsr
    lsr
    lsr
    lsr
    sta (to),y
    iny
    pla
    and #15
    sta (to),y
    iny
    inx
    cpx #8
    bne @pair
    clc
    lda from
    adc #8
    sta from
    bcc @same
    inc from+1
@same:
    inc to+1
    dec row_number
    bne @row
    rom_out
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

; Where each record goes, by number.
.macro destinations part
    .byte part lv_header, part 0, part wall_ns, part wall_ew, part door_tex, part door_vert, part door_x, part door_z
    .byte part door_lock, part secret_x, part secret_z, part actor_x0, part actor_z0, part actor_kind0, part actor_face0
    .byte part actor_patrol0, part turn_x, part turn_face, part turn_row, part row_lo, part row_hi, part picture_bank
    .byte part picture_lo, part picture_hi, part actor_pictures, part kind_health_lo, part region_set, part page_ns
    .byte part SET_PAGES, part SET_SLOT, part PAGE_LIST
.endmacro
dest_lo: destinations <
dest_hi: destinations >
.assert dest_hi - dest_lo = RECORDS, error, "a record without a place"

from_bank:  .byte 0
record:     .byte 0
count:      .word 0
saved_y:    .byte 0
