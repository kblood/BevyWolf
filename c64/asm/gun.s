; The weapon in the player's hand, firing, and what the fire button and the space bar do.
;
; Fire shoots. With nobody in the sights and a shut door or a wall within reach, it opens the door or pushes at the wall
; instead. The space bar only uses, and also closes a door.

SHOT_TICKS   = 17       ; a shot lasts 24/70 of a second
RAPID_TICKS  = 9        ; a rapid weapon fires again half way through
IDLE         = $ff
FIRST_BLOCK  = $20       ; the pictures lie at $4800, 64 bytes each

.segment "BSS"
gun_time:   .res 1      ; 50ths since the shot, IDLE when none
using:      .res 1      ; this press of the button opened something
trigger:    .res 1      ; the button was down the last time

.code
gun_reset:
    lda #IDLE
    sta gun_time
    lda #0
    sta using
    sta trigger
    sta $d017
    lda #(1 << GUN_SPRITES) - 1
    sta $d01c           ; multicolour
    sta $d01d
    sta $d017           ; both ways stretched
    sta $d015
    lda #0
    sta $d01b
    sta $d010
    lda #GUN_SHARED1
    sta $d025
    lda #GUN_SHARED2
    sta $d026
    ldx #0
    ldy #0
@place:
    lda gun_x,x
    sta $d000,y
    lda gun_y,x
    sta $d001,y
    iny
    iny
    inx
    cpx #GUN_SPRITES
    bne @place
    ; fall into gun_frame

; Shows the picture for gun_time.
gun_frame:
    ldx gun_time
    lda #0
    cpx #SHOT_TICKS
    bcs @show
    lda shot_frame,x
@show:
    ldx weapon
    cpx #2
    bne @pistol
    clc
    adc #5
@pistol:
    sta m
    lda #GUN_SPRITES
    jsr mul8
    ldy prod
    ldx #0
@own:
    lda gun_own,y
    sta $d027,x
    iny
    inx
    cpx #GUN_SPRITES
    bne @own
    lda prod
    clc
    adc #FIRST_BLOCK
    ldx #0
@pointer:
    sta SCREEN0 + $3f8,x
    sta SCREEN0 + $7f8,x
    clc
    adc #1
    inx
    cpx #GUN_SPRITES
    bne @pointer
    rts
; 6/70 of a second a picture
shot_frame: .byte 1,1,1,1,1, 2,2,2,2, 3,3,3,3, 4,4,4,4
gun_x: .repeat GUN_SPRITES, I
    .byte <(GUN_X + (I .mod GUN_COLUMNS) * 48)
    .endrepeat
gun_y: .repeat GUN_SPRITES, I
    .byte GUN_Y + (I / GUN_COLUMNS) * 42
    .endrepeat

; The space bar and the right button use, once for each press.
use_keys:
    lda spacekey
    beq @up
    lda space_was
    bne @right
    lda #1
    sta space_was
    jsr use
    jmp @right
@up:
    sta space_was
@right:
    lda buttons
    and #1
    beq @rightup
    lda right_was
    bne @done
    lda #1
    sta right_was
    jmp use
@rightup:
    sta right_was
@done:
    rts

; The button, in u.
gun:
    lda gun_time
    cmp #IDLE
    beq @idle
    clc
    adc ticks
    sta gun_time
    cmp #SHOT_TICKS
    bcc @idle
    lda #IDLE
    sta gun_time
@idle:
    lda u
    and #16
    bne @down
    sta trigger
    sta using
    jmp gun_frame
@down:
    lda using
    bne @done
    lda trigger
    bne @repeat
    ; a new press
    jsr sighted
    bcs @shoot
    jsr reach
    bcc @shoot
    lda #1
    sta using
    sta trigger
    jsr use_open
    jmp gun_frame
@repeat:
    lda weapon
    cmp #2
    bne @done
    lda gun_time
    cmp #IDLE
    beq @shoot
    cmp #RAPID_TICKS
    bcc @done
    bcs @fire
@shoot:
    lda gun_time
    cmp #IDLE
    bne @done           ; the last shot is not over
@fire:
    lda #1
    sta trigger
    lda ammo
    beq @done
    dec ammo
    lda #0
    sta gun_time
    jsr hit
@done:
    jmp gun_frame


