; The floor in memory, going from one floor to the next, and the elevator.
;
; The converter (convert/src/floor.rs) writes each floor as records; asm/loader.s puts them where these labels are.

MAXSECRETS = 192
MAXKINDS = 8
MAXDROPS = 96

.segment "LVA"
lv_header:
start_x:      .res 2
start_z:      .res 2
start_angle:  .res 2
lv_doors:     .res 1
lv_secrets:   .res 1
lv_actors:    .res 1
lv_things:    .res 2
things_bank:  .res 1
things_at:    .res 2
jamb_ns:      .res 1
jamb_ew:      .res 1
floor_number: .res 1
next_floor:   .res 1
secret_floor: .res 1
switch_kind:  .res 1        ; the map's value for the elevator's switch, 0 none
pressed_kind: .res 1
clip_pic:     .res 1
gun_pic:      .res 1
key_pic:      .res 1
lv_pictures:  .res 1
lv_sets:      .res 1
lv_pages:     .res 1
lv_alternates: .res 1       ; tiles that make the switch lead to the secret floor
alternate_x:  .res 8
alternate_z:  .res 8
lv_music:     .res 1        ; the floor's track
lv_treasures: .res 1        ; how much treasure there is
lv_par:       .res 2        ; seconds, 0 none
.assert * - lv_header = 48, error, "the header"
wall_ns:      .res 64
wall_ew:      .res 64
door_tex:     .res 64
door_vert:    .res 64
door_x:       .res 64
door_z:       .res 64
door_lock:    .res 64       ; 0 none, 1 gold, 2 silver: as the bits of keys
secret_x:     .res MAXSECRETS
secret_z:     .res MAXSECRETS
actor_x0:     .res MAXACTORS
actor_z0:     .res MAXACTORS
actor_kind0:  .res MAXACTORS
actor_face0:  .res MAXACTORS
actor_patrol0: .res MAXACTORS
turn_x:       .res 128
turn_face:    .res 128
turn_row:     .res 65       ; the first turning place of each row

.segment "LVB"
row_lo:       .res 65       ; the first thing of each row
row_hi:       .res 65
picture_bank: .res 256
picture_lo:   .res 256
picture_hi:   .res 256
actor_pictures: .res 32 * MAXKINDS
; what each kind is and does, MAXKINDS of each
kind_health_lo: .res MAXKINDS
kind_health_hi: .res MAXKINDS
kind_pace:    .res MAXKINDS
kind_patrol:  .res MAXKINDS
kind_attack:  .res MAXKINDS  ; 0 bites, 1 shoots, 2 throws, 3 throws and backs away, 4 a ghost
kind_least:   .res MAXKINDS  ; a bite's harm, or the least of a thrown thing's
kind_reach:   .res MAXKINDS
kind_wait:    .res MAXKINDS
kind_reaction: .res MAXKINDS
kind_pain:    .res MAXKINDS
kind_score:   .res MAXKINDS  ; hundreds, in decimal
kind_drop:    .res MAXKINDS  ; 0 nothing, 1 a clip, 2 a machine gun or a clip, 3 the gold key
kind_morph:   .res MAXKINDS  ; the kind a boss turns into, $ff none
kind_victory: .res MAXKINDS  ; its death ends the floor
kind_alert:   .res MAXKINDS  ; its sounds, $ff none
kind_shot:    .res MAXKINDS
kind_scream:  .res MAXKINDS
kind_skill_lo: .res 4 * MAXKINDS    ; health by difficulty
kind_skill_hi: .res 4 * MAXKINDS
kind_missile: .res MAXKINDS    ; the two pictures of what it throws
kind_missile2: .res MAXKINDS
kind_flight:  .res MAXKINDS    ; and how far that goes for each 50th, at most
region_set:   .res 64
page_ns:      .res 64
page_ew:      .res 64
page_door:    .res 64

.segment "MAP"
map:          .res 4096

.segment "BSS"
floor:        .res 1        ; which is being played
leaving:      .res 1        ; 50ths until the next floor is loaded, 0 when nobody leaves
going_to:     .res 1
keys:         .res 1        ; 1 gold, 2 silver
door_last:    .res 1        ; the last door's number, $ff without doors
actors:       .res 1        ; how many there are
actor_last:   .res 1
castdoors:    .res 64

LEAVE_TICKS  = 25

.code
; Floor A, from the cartridge. The screen is dark meanwhile: the loader works in the bitmap.
load_floor:
    sta floor
    sei
    jsr sound_hush
    lda #$0b
    sta $d011
    lda #0
    sta $d015
    sta $d020
    jsr load_overlay
    jsr loader

    jsr floor_start     ; in the loader, which is still there
    ; the bitmap of the view, over the loader, and empty screens
    jsr view_bitmap
    ldx #0
    txa
@clear:
    sta SCREEN0,x
    sta SCREEN0+$100,x
    sta SCREEN0+$200,x
    sta SCREEN0+$300,x
    sta SCREEN0+$400,x
    sta SCREEN0+$500,x
    sta SCREEN0+$600,x
    sta SCREEN0+$700,x
    inx
    bne @clear
    jsr fresh_screens
    jsr gun_reset
    jsr hud_reset
    lda frames
    sta last
    lda #$08
    sta $d018
    lda #$3b
    sta $d011
    lda #1
    sta $d019
    cli
    lda lv_music
    jmp play_song

; The loader and what else is needed only meanwhile, from its bank into the bitmap.
load_overlay:
    lda #<$8000
    sta val
    lda #>$8000
    sta val+1
    lda #<__OVL_START__
    sta res
    lda #>__OVL_START__
    sta res+1
    lda #OVL_BANK
    rom_in
    ldx #>(__OVL_LAST__ - __OVL_START__ + 255)
    ldy #0
@copy:
    lda (val),y
    sta (res),y
    iny
    bne @copy
    inc val+1
    inc res+1
    dex
    bne @copy
    rom_out
    rts

; The view's bitmap: in every cell the upper four lines set, the lower four clear.
view_bitmap:
    lda #<BITMAP
    sta mp
    lda #>BITMAP
    sta mp+1
    ldx #25             ; 20 character rows of view, 6400 bytes
@page:
    ldy #0
@byte:
    tya
    and #4
    beq @upper
    lda #0
    beq @put
@upper:
    lda #$ff
@put:
    sta (mp),y
    iny
    bne @byte
    inc mp+1
    dex
    bne @page
    rts

; The first screen is shown next, and the second written to.
fresh_screens:
    lda #0
    sta pending
    sta shown
    sta back
    jsr aim_screen      ; the column code writes to the first screen again
    lda #1
    sta back
    rts

; The floor is left in a moment, for floor A.
leave_for:
    sta going_to
    lda #LEAVE_TICKS
    sta leaving
    rts

; From the main loop: is it time?
going:
    lda leaving
    beq @no
    sec
    sbc ticks
    bcc @now
    beq @now
    sta leaving
@no:
    rts
@now:
    lda #FE_TALLY       ; the statistics, or the end of the episode
    jsr front
    bcc :+              ; a saved game was taken up, or nothing
    jmp load_floor
:   rts

; The elevator's switch, on the east or west face of the tile next to the player, when they look that way. Carry set
; if it was there and is now pressed.
try_switch:
    lda switch_kind
    beq @no
    lda leaving
    bne @no
    jsr looking
    lda cx
    cmp cz
    bcc @no
    ldx px+1
    inx
    lda negx
    beq @east
    dex
    dex
@east:
    txa
    ldy pz+1
    jsr solid           ; for mp
    ldy #0
    lda (mp),y
    cmp switch_kind
    bne @no
    lda pressed_kind
    sta (mp),y
    lda #SND_LEVELDONE
    jsr play_sfx
    ldy #0
    lda #$ff
    sta castfor+1       ; cast again: the wall looks different
    ; standing on one of the secret floor's tiles?
    ldx lv_alternates
    beq @usual
@alternate:
    lda alternate_x-1,x
    cmp px+1
    bne @other
    lda alternate_z-1,x
    cmp pz+1
    bne @other
    lda secret_floor
    jsr leave_for
    sec
    rts
@other:
    dex
    bne @alternate
@usual:
    lda next_floor
    jsr leave_for
    sec
    rts
@no:
    clc
    rts
