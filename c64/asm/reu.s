; A RAM expansion (REU), used where it pays; without one the program runs as before. It is filled while a floor is
; loaded:
;   - for every angle, the eight bytes the caster would work out for a ray of it (once)
;   - every column of every picture of the floor, unpacked to a byte for a texel
;   - the sets of wall textures and their tables: all of the floor's wall pages, sixteen for each region of the map
;
; Its registers are read and written only with the chips switched in ($01 = $35).

REU_CMD  = $df01
REU_C64  = $df02        ; two bytes
REU_AT   = $df04        ; two bytes and the bank
REU_BANK = $df06
REU_LEN  = $df07        ; two bytes
REU_IRQ  = $df09
REU_CTRL = $df0a
STASH       = $90       ; to the REU
FETCH       = $91       ; from it
FETCH_AGAIN = $b1       ; from it, and the addresses and the length are put back afterwards

PICTURE_BANK = 1        ; picture n, column u: n * 1024 + u * 32
SET_BANK     = 5        ; set k: textures at k * $2000; its tables at k * 256 + $2000 in bank 0
LAST_BANK    = 7        ; what must be there: 512 K

.segment "BSS"
reuon:    .res 1
reu_known: .res 1       ; it has been looked for
reu_there: .res 1       ; and found
reu_rayed: .res 1       ; its rays have been made
reu_holds: .res 1       ; the floor whose pictures and textures it has, and one more; 0 none
cur_set:  .res 1        ; whose textures are in place
pic_page: .res 1        ; the picture being drawn: the middle byte of its place

.segment "CODELOW"      ; where the KERNAL had its screen
; The textures and tables of the region the player is in.
reu_region:
    lda reuon
    beq @done
    lda pz+1
    and #$f8
    sta tmp
    lda px+1
    lsr
    lsr
    lsr
    ora tmp
    tax
    lda region_set,x
    cmp cur_set
    beq @done
    sta cur_set
    ; the upper nibbles' table at $8000 and the lower at $9000, 4 K each, lower first in the REU
    ldx #0
    stx REU_C64
    stx REU_AT
    stx REU_LEN
    stx REU_IRQ
    stx REU_CTRL
    lda #>texlo
    jsr @half
    lda #>texhi
    jsr @half
    ; the caster's tables
    lda #<wall_ns
    sta REU_C64
    lda #>wall_ns
    sta REU_C64+1
    lda cur_set
    clc
    adc #$20
    sta REU_AT+1
    stx REU_AT
    stx REU_BANK
    stx REU_LEN+1
    lda #192
    sta REU_LEN
    lda #FETCH
    sta REU_CMD
    ; both screens must be painted afresh
    lda #$ff
    ldx #79
@column:
    sta oldp,x
    dex
    bpl @column
@done:
    rts
@half:                  ; A: the page of the C64's side; the lower half comes first
    sta REU_C64+1
    stx REU_C64
    cmp #>texlo
    php
    lda cur_set
    lsr
    lsr
    lsr
    clc
    adc #SET_BANK
    sta REU_BANK
    lda cur_set
    asl
    asl
    asl
    asl
    asl
    plp
    beq @lower
    ora #$10
@lower:
    sta REU_AT+1
    stx REU_AT
    stx REU_LEN
    lda #$10
    sta REU_LEN+1
    lda #FETCH
    sta REU_CMD
    rts

; Before casting: a ray's numbers go straight into their eight zero page places.
reu_rays:
    lda reuon
    beq @done
    lda #<negx
    sta REU_C64
    lda #0
    sta REU_C64+1
    sta REU_BANK
    sta REU_LEN+1
    sta REU_IRQ
    sta REU_CTRL
    lda #8
    sta REU_LEN
@done:
    rts

; Before the columns of a picture, number A. The chips are switched out here.
reu_picture:
    inc $01
    tax
    asl
    asl
    sta pic_page
    txa
    lsr
    lsr
    lsr
    lsr
    lsr
    lsr
    clc
    adc #PICTURE_BANK
    sta REU_BANK
    lda #<colbuf
    sta REU_C64
    lda #>colbuf
    sta REU_C64+1
    lda #TEXELS
    sta REU_LEN
    lda #0
    sta REU_LEN+1
    sta REU_IRQ
    sta REU_CTRL
    dec $01
    rts

; The colours of texture column A into colbuf, as unpack makes them.
reu_column:
    inc $01
    tax
    lsr
    lsr
    lsr
    ora pic_page
    sta REU_AT+1
    txa
    asl
    asl
    asl
    asl
    asl
    sta REU_AT
    lda #FETCH_AGAIN
    sta REU_CMD
    dec $01
    rts

; ---- filling it ------------------------------------------------------------------------------------------------
; Part of the loader (loader.s).

.segment "LOADER"
reu_find:
    lda #1
    sta reu_known
    ; do the registers hold what is written?
    ldx #$55
    jsr @holds
    bne @none
    ldx #$aa
    jsr @holds
    bne @none
    ; and is the last bank there, and its own? A smaller REU either repeats an earlier bank there or has nothing.
    ; The other bank is written last, so that what lingers on the way is not what is asked for.
    lda #$5a
    ldx #LAST_BANK
    jsr @mark
    lda #$a5
    ldx #PICTURE_BANK
    jsr @mark
    ldx #LAST_BANK
    jsr @read
    cmp #$5a
    bne @none
    ldx #PICTURE_BANK
    jsr @read
    cmp #$a5
    bne @none
    lda #1
    sta reu_there
@none:
    rts
@holds:
    stx REU_C64
    stx REU_AT
    cpx REU_C64
    bne @no
    cpx REU_AT
@no:
    rts
@read:
    lda #0
    sta tmp
    stx REU_BANK
    lda #FETCH
    jsr byte_at_zero
    lda tmp
    rts
@mark:
    sta tmp
    stx REU_BANK
    lda #STASH
; One byte between tmp and the start of the bank.
byte_at_zero:
    pha
    lda #<tmp
    sta REU_C64
    lda #0
    sta REU_C64+1
    sta REU_AT
    sta REU_AT+1
    sta REU_LEN+1
    sta REU_IRQ
    sta REU_CTRL
    lda #1
    sta REU_LEN
    pla
    sta REU_CMD
    rts

reu_fill:
    lda reu_rayed
    bne @rayed
    inc reu_rayed
    jsr fill_rays
@rayed:
    jsr fill_pictures
    jmp fill_sets

; As the caster has it: direction, then the way to the next boundary each way.
fill_rays:
    lda #0
    sta ray
    sta ray+1
@angle:
    jsr direction
    ldy rx
    lda rx256
    bne @dx0
    lda delta_lo,y
    ldx delta_hi,y
    jmp @dx
@dx0:
    lda delta_lo+256
    ldx delta_hi+256
@dx:
    sta dx
    stx dx+1
    ldy rz
    lda rz256
    bne @dz0
    lda delta_lo,y
    ldx delta_hi,y
    jmp @dz
@dz0:
    lda delta_lo+256
    ldx delta_hi+256
@dz:
    sta dz
    stx dz+1
    lda #<negx
    sta REU_C64
    lda #0
    sta REU_C64+1
    sta REU_BANK
    sta REU_LEN+1
    lda #8
    sta REU_LEN
    lda ray+1
    sta tmp
    lda ray
    asl
    rol tmp
    asl
    rol tmp
    asl
    rol tmp
    sta REU_AT
    lda tmp
    sta REU_AT+1
    lda #STASH
    sta REU_CMD
    inc ray
    bne @angle
    inc ray+1
    lda ray+1
    cmp #4
    bne @angle
    rts

; nx: the picture, nz: its column.
fill_pictures:
    lda #0
    sta nx
@picture:
    ldy nx
    lda picture_lo,y
    sta pic
    lda picture_hi,y
    sta pic+1
    lda picture_bank,y
    rom_in              ; the picture's bank stays chosen: unpack reads it
    ldy #2
    lda (pic),y
    sta pic_w
    iny
    lda (pic),y
    clc
    adc #1
    lsr
    sta stride
    rom_out
    jsr unpack_setup
    lda #0
    sta nz
@column:
    lda nz
    jsr unpack
    lda nx
    jsr reu_picture_set
    lda nz
    lsr
    lsr
    lsr
    ora pic_page
    sta REU_AT+1
    lda nz
    asl
    asl
    asl
    asl
    asl
    sta REU_AT
    lda #STASH
    sta REU_CMD
    inc nz
    lda nz
    cmp pic_w
    bcc @column
    inc nx
    lda nx
    cmp lv_pictures
    bne @picture
    rts

; reu_picture, for a caller with the chips in, who keeps them.
reu_picture_set:
    dec $01
    jsr reu_picture
    inc $01
    rts

; Variables while the sets are built.
set_number = nx
slot_number = nx+1
row_number = nz
slots = dist            ; the set's table from page to place
from = src              ; the texture's row
to = mp

fill_sets:
    lda #0
    sta set_number
@set:
    lda #0
    sta slot_number
@slot:
    ; set_pages[set * 16 + slot], a page of the floor, and that one's page in the library
    lda set_number
    asl
    asl
    asl
    asl
    ora slot_number
    tax
    lda set_number
    lsr
    lsr
    lsr
    lsr
    clc
    adc #>SET_PAGES
    sta @entry+2
@entry:
    lda SET_PAGES,x
    tax
    lda PAGE_LIST,x
    ldy #>BUILD
    jsr expand_page
    inc slot_number
    lda slot_number
    cmp #16
    bne @slot
    ; the lower nibbles, then the same moved up
    jsr stash_half
    ldx #16
    lda #>BUILD
    sta to+1
    ldy #0
    sty to
@up:
    lda (to),y
    asl
    asl
    asl
    asl
    sta (to),y
    iny
    bne @up
    inc to+1
    dex
    bne @up
    jsr stash_half_up
    jsr build_tables
    inc set_number
    lda set_number
    cmp lv_sets
    jne @set
    rts

stash_half:
    lda #0
    beq stash_texture
stash_half_up:
    lda #$10
stash_texture:
    sta tmp
    lda set_number
    lsr
    lsr
    lsr
    clc
    adc #SET_BANK
    sta REU_BANK
    lda set_number
    asl
    asl
    asl
    asl
    asl
    ora tmp
    sta REU_AT+1
    lda #0
    sta REU_AT
    sta REU_C64
    sta REU_LEN
    lda #>BUILD
    sta REU_C64+1
    lda #$10
    sta REU_LEN+1
    lda #STASH
    sta REU_CMD
    rts

; wall_ns, wall_ew and door_tex for the set: the place of each one's page, in sixteens.
build_tables:
    ; the set's 64 places
    lda set_number
    lsr
    lsr
    clc
    adc #>SET_SLOT
    sta slots+1
    lda set_number
    lsr
    ror
    ror
    and #$c0
    sta slots
    ldx #0
@entry:
    txa
    and #63
    tay
    cpx #64
    bcs @ew
    lda page_ns,y
    jmp @page
@ew:
    cpx #128
    bcs @door
    lda page_ew,y
    jmp @page
@door:
    lda page_door,y
@page:
    tay
    lda (slots),y
    asl
    asl
    asl
    asl
    sta BUILD,x
    inx
    cpx #192
    bne @entry
    lda #0
    sta REU_C64
    sta REU_AT
    sta REU_BANK
    sta REU_LEN+1
    lda #>BUILD
    sta REU_C64+1
    lda set_number
    clc
    adc #$20
    sta REU_AT+1
    lda #192
    sta REU_LEN
    lda #STASH
    sta REU_CMD
    rts
