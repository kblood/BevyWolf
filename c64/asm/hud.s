; The status bar in the five character rows under the view. Its bitmap is shared by the two screens; the colours are
; written into both.

HUDROW = 20             ; the first of its character rows

.segment "BSS"
hud_health: .res 1      ; what the bar shows
hud_ammo:   .res 1
hud_lives:  .res 1
hud_score:  .res 3
hud_face:   .res 1
hud_weapon: .res 1
hud_keys:   .res 1
hud_look:   .res 1      ; where BJ looks: 0 ahead, 1 and 2 to the sides
hud_beat:   .res 1      ; half a second at a time
hud_step:   .res 1
digits:     .res 7
digit_col:  .res 1
digit_count: .res 1

.assert FACES_BANK = ICONS_BANK .and FACES_BANK = KEYS_BANK, error, "one bank for the bar"
.code
; Colours for both screens, and nothing shown yet.
hud_reset:
    ldx #199
@colour:
    lda hud_colours,x
    sta SCREEN0 + HUDROW * 40,x
    sta SCREEN0 + $400 + HUDROW * 40,x
    dex
    cpx #255
    bne @colour
    lda #$ff
    sta hud_health
    sta hud_ammo
    sta hud_lives
    sta hud_score+2
    sta hud_face
    sta hud_weapon
    sta hud_keys
    ; the floor: three places ending before column 4
    lda floor_number
    jsr three_places
    lda #1
    jsr show_digits
    jmp face_reset

hud_update:
    jsr face_glance
    lda health
    cmp hud_health
    beq @ammo
    sta hud_health
    jsr three_places
    lda #21
    jsr show_digits
    jsr show_face
@ammo:
    lda ammo
    cmp hud_ammo
    beq @lives
    sta hud_ammo
    jsr three_places
    lda #26
    jsr show_digits
@lives:
    lda lives
    cmp hud_lives
    beq @score
    sta hud_lives
    jsr three_places    ; two places are enough
    lda digits+1
    sta digits
    lda digits+2
    sta digits+1
    lda #2
    sta digit_count
    lda #13
    jsr show_digits
@score:
    lda score
    cmp hud_score
    bne @draw
    lda score+1
    cmp hud_score+1
    bne @draw
    lda score+2
    cmp hud_score+2
    beq @weapon
@draw:
    ldx #2
@keep:
    lda score,x
    sta hud_score,x
    dex
    bpl @keep
    jsr score_places
    lda #5
    jsr show_digits
@weapon:
    lda keys
    cmp hud_keys
    beq @icon
    sta hud_keys
    jsr show_keys
@icon:
    lda weapon
    cmp hud_weapon
    beq @done
    sta hud_weapon
    jmp show_icon
@done:
    rts

; A as three digits without leading noughts. A digit is its picture's number: 0 blank, 1 to 10.
three_places:
    ldx #0
@hundreds:
    cmp #100
    bcc @tens
    sbc #100
    inx
    bne @hundreds
@tens:
    ldy #0
@ten:
    cmp #10
    bcc @ones
    sbc #10
    iny
    bne @ten
@ones:
    clc
    adc #1
    sta digits+2
    lda #0
    sta digits
    sta digits+1
    cpx #0
    beq @nohundred
    inx
    stx digits
    iny
    sty digits+1
    bne @done
@nohundred:
    cpy #0
    beq @done
    iny
    sty digits+1
@done:
    lda #3
    sta digit_count
    rts

; The score, six decimal digits in three bytes, in seven places.
score_places:
    lda #0
    sta digits
    ldx #2
    ldy #1
@byte:
    lda hud_score,x
    lsr
    lsr
    lsr
    lsr
    sta digits,y
    iny
    lda hud_score,x
    and #15
    sta digits,y
    iny
    dex
    bpl @byte
    ; leading noughts are blank, the last is not
    ldy #0
@lead:
    cpy #6
    beq @rest
    lda digits,y
    bne @rest
    iny
    bne @lead
@rest:
    ldx #0
@blank:
    sty tmp
    cpx tmp
    bcs @number
    lda #0
    sta digits,x
    inx
    bne @blank
@number:
    cpx #7
    beq @done
    inc digits,x
    inx
    bne @number
@done:
    lda #7
    sta digit_count
    rts

; Draws digit_count digits from column A, in character rows 2 and 3 of the bar.
show_digits:
    sta digit_col
    ldx #0
@digit:
    stx tmp+2
    lda digits,x
    ; source: hud_digits + digit * 16
    asl
    asl
    asl
    asl
    clc
    adc #<hud_digits
    sta val
    lda #>hud_digits
    adc #0
    sta val+1
    lda digit_col
    clc
    adc tmp+2
    ldx #HUDROW + 2
    jsr cell_address
    ldy #7
@upper:
    lda (val),y
    sta (res),y
    dey
    bpl @upper
    lda val
    clc
    adc #8
    sta val
    bcc @same
    inc val+1
@same:
    lda res
    clc
    adc #<320
    sta res
    lda res+1
    adc #>320
    sta res+1
    ldy #7
@lower:
    lda (val),y
    sta (res),y
    dey
    bpl @lower
    ldx tmp+2
    inx
    cpx digit_count
    bne @digit
    rts

; res = the bitmap address of column A, character row X.
cell_address:
    sta res
    lda #0
    asl res
    rol
    asl res
    rol
    asl res
    rol
    sta res+1
    lda res
    clc
    adc rows_lo - HUDROW,x
    sta res
    lda res+1
    adc rows_hi - HUDROW,x
    sta res+1
    rts
rows_lo: .repeat 5, I
    .byte <(BITMAP + (HUDROW + I) * 320)
    .endrepeat
rows_hi: .repeat 5, I
    .byte >(BITMAP + (HUDROW + I) * 320)
    .endrepeat

; BJ's face is five rows of three cells in the bar's bitmap, with four sprites over it that give every cell two
; colours more: two side by side in the list, one pair over the upper two rows and one over the rest. The sprite
; bytes are 64 apart, so the upper pair's 128 bytes and the lower pair's lie where the video chip's bank has room.
FACE_UPPER = $5f80      ; behind the caster's CACHE
FACE_LOWER = $7f80      ; behind the bitmap
FACE_Y     = 50 + 160   ; the bar's first line, as sprites count
.import __CACHE_RUN__, __CACHE_SIZE__
.assert __CACHE_RUN__ + __CACHE_SIZE__ <= FACE_UPPER, lderror, "the cache has grown into the face's sprites"

.segment "BARCODE"
; Sets the sprites up and draws the face. (gun_reset switches them on.)
face_reset:
    ldx #3
@sprite:
    lda face_blocks,x
    sta SCREEN0 + $3fc,x
    sta SCREEN0 + $7fc,x
    lda face_colours,x
    sta $d02b,x
    txa
    asl
    tay
    lda #FACE_X
    sta $d008,y
    lda face_lines,x
    sta $d009,y
    dex
    bpl @sprite
    lda #0
    sta hud_look
    sta hud_step
    jmp show_face

; The face for the health left and where he looks: three to each of seven bands, and death.
show_face:
    lda #100
    sec
    sbc health
    lsr
    lsr
    lsr
    lsr
    cmp #6
    bcc @band
    lda #6
@band:
    sta m
    asl
    adc m               ; (carry clear) three times the band
    adc hud_look
    ldx health
    bne @alive
    lda #21
@alive:
    cmp hud_face
    bne @draw
    rts
@draw:
    sta hud_face
    ; 135 bytes each
    sta m
    lda #135
    jsr mul8
    lda prod
    clc
    adc #<FACES_AT
    sta val
    lda prod+1
    adc #>FACES_AT
    sta val+1
    lda #17
    sta digit_col
    lda #3
    sta tmp+2           ; cells across
    lda #0
    ldx #5              ; rows
    jsr patch
    ; its sprites: a page each, in another bank
    lda #FACESPR_BANK
    rom_in
    .assert <FACESPR_AT = 0, error, "the faces' sprites start a page"
    lda #0
    sta val
    lda hud_face
    clc
    adc #>FACESPR_AT
    sta val+1
    ldy #127
@upper:
    lda (val),y
    sta FACE_UPPER,y
    dey
    bpl @upper
    lda #128
    sta val
    ldy #127
@lower:
    lda (val),y
    sta FACE_LOWER,y
    dey
    bpl @lower
    rom_out
    ; red for the blood
    lda #FACE_COLOUR2
    ldx hud_face
    cpx #FACE_HURT
    bcc @unhurt
    lda #FACE_BLOOD
@unhurt:
    sta $d02d
    rts
.code
face_blocks:  .byte (FACE_UPPER - $4000) / 64, (FACE_UPPER - $4000) / 64 + 1
              .byte (FACE_LOWER - $4000) / 64, (FACE_LOWER - $4000) / 64 + 1
face_colours: .byte FACE_COLOUR0, FACE_COLOUR1, FACE_COLOUR2, FACE_COLOUR3
face_lines:   .byte FACE_Y, FACE_Y, FACE_Y + 16, FACE_Y + 16

; BJ looks about: every 32 frames the next of sixteen glances.
face_glance:
    lda frames
    and #32
    cmp hud_beat
    beq @same
    sta hud_beat
    inc hud_step
    lda hud_step
    and #15
    tax
    lda glances,x
    sta hud_look
    jmp show_face
@same:
    rts
glances: .byte 0,0,0,1,0,0,2,0,0,0,1,1,0,2,0,0

; The keys held: two cells wide, the height of the bar.
show_keys:
    sta m               ; A: hud_keys
    lda #90
    jsr mul8
    lda prod
    clc
    adc #<KEYS_AT
    sta val
    lda prod+1
    adc #>KEYS_AT
    sta val+1
    lda #30
    sta digit_col
    lda #2
    sta tmp+2
    lda #0
    ldx #5
    jmp patch

show_icon:
    ; 162 bytes each
    lda weapon
    sta m
    lda #162
    jsr mul8
    lda prod
    clc
    adc #<ICONS_AT
    sta val
    lda prod+1
    adc #>ICONS_AT
    sta val+1
    lda #32
    sta digit_col
    lda #6
    sta tmp+2
    lda #1
    ldx #3
    ; fall into patch

; Copies X rows of tmp+2 cells at column digit_col from row A of the bar: the bitmap from val, then the colours.
patch:
    pha
    lda #FACES_BANK     ; faces, weapons and keys lie in one bank
    rom_in
    pla
    sta hud_row
    stx hud_rows
    stx tmp+1
    lda hud_row
    sta digit_count     ; the row being copied
@rows:
    lda digit_count
    clc
    adc #HUDROW
    tax
    lda digit_col
    jsr cell_address
    lda tmp+2
    asl
    asl
    asl
    tay
    dey
@bytes:
    lda (val),y
    sta (res),y
    dey
    bpl @bytes
    lda tmp+2
    asl
    asl
    asl
    jsr advance
    inc digit_count
    dec tmp+1
    bne @rows
    ; val is at the colours
    ldx hud_row
    lda colour_lo,x
    clc
    adc digit_col
    sta res
    lda colour_hi,x
    adc #0
    sta res+1
@colourrow:
    ldy tmp+2
    dey
@colour:
    lda (val),y
    sta (res),y
    pha
    lda res+1
    eor #4              ; the other screen
    sta res+1
    pla
    sta (res),y
    lda res+1
    eor #4
    sta res+1
    dey
    bpl @colour
    lda tmp+2
    jsr advance
    lda res
    clc
    adc #40
    sta res
    bcc @there
    inc res+1
@there:
    dec hud_rows
    bne @colourrow
    rom_out
    rts

; val on by A.
advance:
    clc
    adc val
    sta val
    bcc @done
    inc val+1
@done:
    rts
colour_lo: .repeat 5, I
    .byte <(SCREEN0 + (HUDROW + I) * 40)
    .endrepeat
colour_hi: .repeat 5, I
    .byte >(SCREEN0 + (HUDROW + I) * 40)
    .endrepeat

.segment "BSS"
hud_row:  .res 1
hud_rows: .res 1
.code
