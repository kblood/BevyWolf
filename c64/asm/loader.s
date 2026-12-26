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
    bne :+
    jmp @done
:   sta record
    jsr next_byte
    sta count
    jsr next_byte
    sta count+1
    lda record
    and #$7f
    tax
    lda dest_lo-1,x
    sta mp
    lda dest_hi-1,x
    sta mp+1
    lda record
    bmi @runs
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
    ; Packed: a byte below 128 and that many bytes as they are, or 126 + how often the next one comes; nought ends.
@runs:
    jsr next_byte
    cmp #0
    beq @next
    bmi @run
    sta count
@literal:
    jsr next_byte
    jsr put_byte
    dec count
    bne @literal
    beq @runs
@run:
    sec
    sbc #126
    sta count
    jsr next_byte
    sta run_byte
@again:
    lda run_byte
    jsr put_byte
    dec count
    bne @again
    beq @runs
@next:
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

put_byte:
    ldy #0
    sta (mp),y
    inc mp
    bne :+
    inc mp+1
:   rts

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
run_byte:   .byte 0
record:     .byte 0
count:      .word 0
saved_y:    .byte 0

; ---- what is done once, at start, and once for each floor: here, where it costs no memory --------

.segment "LOADER"
init_once:
    ; all variables nought
    lda #<__BSS_RUN__
    sta mp
    lda #>__BSS_RUN__
    sta mp+1
    ldx #>(__BSS_SIZE__ + 255)
    ldy #0
    tya
@zeroes:
    sta (mp),y
    iny
    bne @zeroes
    inc mp+1
    dex
    bne @zeroes
    jsr make_squares    ; after relocate: the file lay where the tables go

    ldx #11
    lda #0
@zero:
    sta flags,x
    dex
    bpl @zero
    sta frames
    sta aimed           ; the column code is as assembled: it writes to the first screen
    jsr sound_reset
    jsr input_reset
    jsr player_reset
    lda $d012
    sta seed
    lda #$a5
    sta seed+1

    rts

; Run once, after the file's blocks have been moved out of where the tables go.
make_squares:
    ; tmp: n * n in three bytes, val: n
    lda #0
    sta tmp
    sta tmp+1
    sta tmp+2
    sta val
    sta val+1
    sta sq_lo           ; (the loop starts at n = 0, so this is only for the reader)
@next:
    lda tmp+2
    lsr
    sta res+1
    lda tmp+1
    ror
    sta res
    lda tmp
    ror
    lsr res+1
    ror res
    ror
    ; A: n * n / 4, low byte; res: its high byte
    ldx val
    ldy val+1
    bne @upper
    sta sq_lo,x
    lda res
    sta sq_hi,x
    jmp @add
@upper:
    sta sq_lo+256,x
    lda res
    sta sq_hi+256,x
@add:
    ; (n + 1)^2 = n^2 + 2n + 1
    lda val
    sec
    rol
    sta res
    lda val+1
    rol
    sta res+1
    clc
    lda tmp
    adc res
    sta tmp
    lda tmp+1
    adc res+1
    sta tmp+1
    bcc :+
    inc tmp+2
:   inc val
    bne @next
    inc val+1
    lda val+1
    cmp #2
    bne @next
    ; nsq[i] = sq(|i - 255|): from 255 down and up together
    ldx #0
    ldy #255
@low:                   ; i = 0..255: sq(255 - i)
    lda sq_lo,y
    sta nsq_lo,x
    lda sq_hi,y
    sta nsq_hi,x
    inx
    dey
    cpx #0
    bne @low
    ldx #0
@high:                  ; i = 256..511: sq(i - 255) = sq(x + 1)
    lda sq_lo+1,x
    sta nsq_lo+256,x
    lda sq_hi+1,x
    sta nsq_hi+256,x
    inx
    bne @high
    ldx #0
@nibble:
    txa
    lsr
    lsr
    lsr
    lsr
    sta high_nibble,x
    inx
    bne @nibble
    rts


; The floor as it starts.
floor_start:
    ldx #0
    stx play_tics
    stx play_secs
    stx play_secs+1
    stx got_treasure
    stx held

    ; the floor as it starts
    ldx #63
@door:
    lda #0
    sta doorstate,x
    sta dooropen,x
    sta castdoors,x
    dex
    bpl @door
    ldx #79
    lda #$ff
@old:
    sta oldp,x
    sta oldt,x
    dex
    bpl @old
    lda #$ff
    sta castfor+1
    sta cur_set
    ldx lv_doors
    dex
    stx door_last
    lda lv_actors
    sta actors
    ldx lv_actors
    dex
    stx actor_last
    ldx #5
@place:
    lda start_x,x
    sta px,x
    dex
    bpl @place
    lda #0
    sta shift
    sta wantdoor
    sta leaving
    sta keys
    jsr push_reset
    jsr things_reset
    jsr actors_reset
    rts

push_reset:
    lda #0
    tax
@all:
    sta pushed,x
    inx
    cpx #MAXSECRETS
    bne @all
    sta push_on
    rts

things_reset:
    ldx #63
    lda #0
@bit:
    sta taken,x
    dex
    bpl @bit
    sta drops
    sta changed
    sta nears
    sta kept
    lda #$ff
    sta near_x
    lda #4              ; the colour that stands for nothing
    sta colbuf + CLEARED
    rts

actors_reset:
    jsr actors_chosen
    ldx actor_last
    bmi @none
@actor:
    lda actor_x0,x
    sta actor_xh,x
    lda actor_z0,x
    sta actor_zh,x
    lda actor_face0,x
    sta actor_face,x
    lda actor_kind0,x
    tay
    lda actor_patrol0,x
    jsr actor_new
    dex
    bpl @actor
@none:
    lda #NOBODY
    sta target
    lda #0
    sta flash
    sta dying
    sta $d020
    rts

; The floor's actors that are there at this difficulty, moved up to fill the places of those that are not; and the
; health each kind has at it.
actors_chosen:
    ldx #0              ; from
    ldy #0              ; to
@from:
    cpx actors
    beq @done
    lda actor_patrol0,x
    lsr                 ; the lowest difficulty it is at
    cmp skill
    beq @there
    bcs @next
@there:
    lda actor_x0,x
    sta actor_x0,y
    lda actor_z0,x
    sta actor_z0,y
    lda actor_kind0,x
    sta actor_kind0,y
    lda actor_face0,x
    sta actor_face0,y
    lda actor_patrol0,x
    and #1
    sta actor_patrol0,y
    iny
@next:
    inx
    bne @from
@done:
    sty actors
    dey
    sty actor_last
    lda skill
    asl
    asl
    asl                 ; eight kinds
    tax
    ldy #0
@kind:
    lda kind_skill_lo,x
    sta kind_health_lo,y
    lda kind_skill_hi,x
    sta kind_health_hi,y
    inx
    iny
    cpy #MAXKINDS
    bne @kind
    rts

