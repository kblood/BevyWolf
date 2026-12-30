; The weapon in the player's hand, firing, and what the fire button and the space bar do.
;
; Fire shoots. With nobody in the sights and a shut door or a wall within reach, it opens the door or pushes at the wall
; instead. The space bar only uses, and also closes a door. The elevator's switch is thrown by either.

SHOT_TICKS   = 17       ; a shot lasts 24/70 of a second
RAPID_TICKS  = 9        ; the machine gun fires again half way through
CHAIN_TICKS  = 4        ; and the chain gun sooner
GUN_BYTES    = 1280     ; a weapon's five pictures
IDLE         = $ff
FIRST_BLOCK  = $20       ; the pictures lie at $4800, 64 bytes each

.segment "BSS"
gun_time:   .res 1      ; 50ths since the shot, IDLE when none
using:      .res 1      ; this press of the button opened something
trigger:    .res 1      ; the button was down the last time
gun_loaded: .res 1      ; the weapon whose pictures are in place, $ff none
numkey:     .res 1      ; 1 to 4 while that key is down, else 0

.code
gun_reset:
    lda #IDLE
    sta gun_loaded      ; (also $ff: the pictures are not in place)
    sta gun_time
    lda #0
    sta using
    sta trigger
    sta $d017
    lda #(1 << GUN_SPRITES) - 1
    sta $d01c           ; multicolour
    sta $d01d
    sta $d017           ; both ways stretched
    ora #$f0            ; and the four over BJ's face (hud.s)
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
    lda weapon
    cmp gun_loaded
    beq @loaded
    jsr load_gun
@loaded:
    ldx gun_time
    lda #0
    cpx #SHOT_TICKS
    bcs @show
    lda shot_frame,x
@show:
    asl
    asl                 ; four sprites to a picture
    sta tmp
    ldx weapon
    stx m
    lda #20
    jsr mul8
    lda prod
    clc
    adc tmp
    tay
    ldx #0
@own:
    lda gun_own,y
    sta $d027,x
    iny
    inx
    cpx #GUN_SPRITES
    bne @own
    lda tmp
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
; The five pictures of the weapon in hand, from the cartridge to where the sprites are.
load_gun:
    sta gun_loaded
    sta m
    lda #>GUN_BYTES
    jsr mul8
    lda #<GUNS_AT
    sta val
    lda prod
    clc
    adc #>GUNS_AT
    sta val+1
    lda #<$4800
    sta res
    lda #>$4800
    sta res+1
    lda #GUNS_BANK
    rom_in
    ldx #>GUN_BYTES
    ldy #0
@byte:
    lda (val),y
    sta (res),y
    iny
    bne @byte
    inc val+1
    inc res+1
    dex
    bne @byte
    rom_out
    rts
; 6/70 of a second a picture
shot_frame: .byte 1,1,1,1,1, 2,2,2,2, 3,3,3,3, 4,4,4,4
gun_x: .repeat GUN_SPRITES, I
    .byte <(GUN_X + (I .mod GUN_COLUMNS) * 48)
    .endrepeat
gun_y: .repeat GUN_SPRITES, I
    .byte GUN_Y + (I / GUN_COLUMNS) * 42
    .endrepeat

; The keys 1 to 4 take a weapon the player has, while there are rounds for it and no shot is under way. The space
; bar and the right button use, once for each press.
use_keys:
    jsr read_keys
    ldx numkey
    beq @keys
    lda ammo
    beq @keys
    lda gun_time
    cmp #IDLE
    bne @keys
    dex
    cpx arsenal
    beq :+
    bcs @keys
:   stx weapon
    stx chosen
@keys:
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
    lda ammo            ; the last round is gone: out with the knife
    bne @idle
    sta weapon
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
    jsr try_switch      ; the joystick has no space bar
    bcc @noswitch
    lda #1
    sta using
    sta trigger
    jmp gun_frame
@noswitch:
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
    bcc @done
    ldx #RAPID_TICKS
    cmp #3
    bne @rate
    ldx #CHAIN_TICKS
@rate:
    stx tmp
    lda gun_time
    cmp #IDLE
    beq @shoot
    cmp tmp
    bcc @done
    bcs @fire
@shoot:
    lda gun_time
    cmp #IDLE
    bne @done           ; the last shot is not over
@fire:
    lda #1
    sta trigger
    lda weapon
    beq @swing
    lda ammo
    beq @empty
    dec ammo
@swing:
    lda #0
    sta gun_time
    jsr sfx_weapon
    jsr hit
@done:
    jmp gun_frame
@empty:
    sta weapon
    beq @done


