; The enemies: standing and patrolling, noticing, chasing, shooting and biting, being shot and dying, and the
; player's own death. The rules and numbers are wolf-core's, in whole numbers. Times are in 50ths of a second,
; places 256 to the tile, and directions sixteen to the turn: 0 east, 4 south.
;
; What an actor does is worked out once a picture, for the time the last picture took.

STATE_STAND  = 0
STATE_PATROL = 1
STATE_CHASE  = 2        ; has noticed the player
STATE_DYING  = 3
STATE_DEAD   = 4
STATE_FLY    = 5        ; not an actor but what one has thrown, on its way
STATE_GONE   = 6        ; which has landed: a free place
STATE_GHOST  = 7        ; floor 30's: cannot be shot, and hurts whom it touches
ATTACK_BITE  = 0
ATTACK_SHOT  = 1
ATTACK_THROW = 2
ATTACK_FLEE  = 3        ; throws, and backs away from one who comes near
ATTACK_TOUCH = 4
NOBODY       = $ff
DIE_TICKS    = 27       ; three pictures
PAIN_TICKS   = 7
SHOOT_TICKS  = 30
CLOSE_ENOUGH = 26       ; 0.8: no nearer
DEATH_TICKS  = 100      ; lying dead before the floor starts again

.segment "ACTORMEM"
actor_xl:     .res MAXACTORS
actor_xh:     .res MAXACTORS
actor_zl:     .res MAXACTORS
actor_zh:     .res MAXACTORS
actor_kind:   .res MAXACTORS
actor_face:   .res MAXACTORS
actor_state:  .res MAXACTORS
actor_health: .res MAXACTORS
actor_react:  .res MAXACTORS   ; still to wait after noticing
actor_wait:   .res MAXACTORS   ; before the next attack
actor_shoot:  .res MAXACTORS   ; left of the picture of an attack
actor_pain:   .res MAXACTORS
actor_walk:   .res MAXACTORS   ; time spent walking, for the steps
actor_moved:  .res MAXACTORS
actor_time:   .res MAXACTORS   ; since death
actor_health_hi: .res MAXACTORS
.segment "BSS"
ai:           .res 1        ; the actor being worked on
ox:           .res 2        ; from it to the player, signed
oz:           .res 2
ax8:          .res 1        ; the same without sign, 32 to the tile
az8:          .res 1
away:         .res 1        ; the distance, 32 to the tile, 255 for eight tiles and more
bearing:      .res 1        ; the direction of the player
steps_x:      .res 2
steps_z:      .res 2
blocking_door: .res 1
target:       .res 1        ; who is in the sights
target_d:     .res 1        ; and how far, 16 to the tile
flash:        .res 1
dying:        .res 1        ; 50ths left before the floor starts again
seed:         .res 2
samples:      .res 1
pace_first:   .res 1

.segment "TABLES"
; a step of 3, 8 and 16 256ths in each of the sixteen directions
step3x:  .byte 3,3,2,1,0,<-1,<-2,<-3,<-3,<-3,<-2,<-1,0,1,2,3
step8x:  .byte 8,7,6,3,0,<-3,<-6,<-7,<-8,<-7,<-6,<-3,0,3,6,7
step16x: .byte 16,15,11,6,0,<-6,<-11,<-15,<-16,<-15,<-11,<-6,0,6,11,15
step11x: .byte 11,10,8,4,0,<-4,<-8,<-10,<-11,<-10,<-8,<-4,0,4,8,10
step14x: .byte 14,13,10,5,0,<-5,<-10,<-13,<-14,<-13,<-10,<-5,0,5,10,13
step_first: .byte 0, 16, 32, 48, 64     ; into the five: 3, 8, 16, 11 and 14

.code
; ---- starting ----------------------------------------------------------------

; What the player loses of A: a quarter at the easiest.
soften:
    sta tmp
    lda skill
    bne @all
    lsr tmp
    lsr tmp
@all:
    rts

; Actor X, at the middle of its tile: kind Y, state A. Keeps X and Y.
actor_new:
    sta actor_state,x
    lda kind_attack,y
    cmp #ATTACK_TOUCH
    bne :+
    lda #STATE_GHOST
    sta actor_state,x
:   tya
    sta actor_kind,x
    lda kind_health_lo,y
    sta actor_health,x
    lda kind_health_hi,y
    sta actor_health_hi,x
    lda #128
    sta actor_xl,x
    sta actor_zl,x
    lda #0
    sta actor_react,x
    sta actor_wait,x
    sta actor_shoot,x
    sta actor_pain,x
    sta actor_walk,x
    sta actor_moved,x
    sta actor_time,x
    rts

; A: a byte of chance.
random:
    stx tmp+3
    ldx #8
@bit:
    lsr seed+1
    ror seed
    bcc @no
    lda seed+1
    eor #$b4
    sta seed+1
@no:
    dex
    bne @bit
    lda seed
    ldx tmp+3
    rts

; ---- what they do ------------------------------------------------------------

actors_update:
    lda ticks
    beq @done
    lda flags
    and #32             ; the checks: nobody is there
    bne @done
    lda flash
    beq @dark
    sec
    sbc ticks
    bcs @still
    lda #0
@still:
    sta flash
    bne @dark
    sta $d020
@dark:
    ldx #0
@actor:
    cpx actors
    bcs @done
    stx ai
    jsr act
    ldx ai
    inx
    bne @actor
@done:
    rts

; Takes ticks off a time, not below nothing. (Unnamed labels: they leave the @ labels around them alone.)
.macro count_down time
    lda time,x
    beq :++
    sec
    sbc ticks
    bcs :+
    lda #0
:   sta time,x
:
.endmacro

act:
    lda actor_state,x
    cmp #STATE_DYING
    bcc @alive
    beq @dies
    cmp #STATE_FLY
    bcc @dead
    jne @notfly
    jmp fly
@notfly:
    cmp #STATE_GHOST
    beq @alive
@dead:
    rts
@dies:
    lda actor_time,x
    clc
    adc ticks
    sta actor_time,x
    cmp #DIE_TICKS
    bcc @dead
    lda #STATE_DEAD
    sta actor_state,x
    ldy actor_kind,x
    lda kind_victory,y
    beq @nowin
    lda next_floor
    jsr leave_for
@nowin:
    ldy actor_kind,x
    lda kind_morph,y
    bmi @dead
    ; out of the one comes the other
    tay
    lda actors
    cmp #MAXACTORS
    bcs @dead
    lda actor_xh,x
    pha
    lda actor_zh,x
    pha
    lda actor_face,x
    pha
    ldx actors
    lda #STATE_CHASE
    jsr actor_new
    pla
    sta actor_face,x
    pla
    sta actor_zh,x
    pla
    sta actor_xh,x
    stx actor_last
    inc actors
    rts
@alive:
    count_down actor_wait
    count_down actor_shoot
    count_down actor_pain
    lda #0
    sta actor_moved,x
    ; nine tiles off or more along either way: nothing to work out
    lda actor_xh,x
    sec
    sbc px+1
    clc
    adc #8
    cmp #17
    jcs @distant
    lda actor_zh,x
    sec
    sbc pz+1
    clc
    adc #8
    cmp #17
    jcs @distant
    jsr offset
    lda actor_state,x
    cmp #STATE_GHOST
    jeq ghost
    ; can it see the player?
    lda away
    cmp #255
    jeq @unseen
    lda actor_state,x
    cmp #STATE_CHASE
    beq @look
    ; not yet: only close by, or ahead
    lda ax8
    cmp #48
    bcs @ahead
    lda az8
    cmp #48
    bcc @look
@ahead:
    lda bearing
    sec
    sbc actor_face,x
    clc
    adc #4
    and #15
    cmp #9
    jcs @unseen
@look:
    jsr sight
    jcs @unseen
    ldx ai
    lda actor_state,x
    cmp #STATE_CHASE
    beq @seen
    jsr alert
    ; and how long before it does anything
    jsr random
    ldy actor_kind,x
    and kind_reaction,y
    sta m
    inc m
    lda #183            ; tics of a 70th to 50ths
    jsr mul8
    lda prod+1
    sta actor_react,x
@seen:
    count_down actor_react
    lda actor_react,x
    beq @go
    rts
@go:
    lda bearing
    sta actor_face,x
    ldy actor_kind,x
    lda kind_attack,y
    cmp #ATTACK_FLEE
    lda away
    bcc @closer
    cmp #128            ; nearer than four tiles: away
    bcs @closer
    lda bearing
    eor #8
    jmp @walk
@closer:
    cmp #CLOSE_ENOUGH + 1
    bcc @there
    lda bearing
@walk:
    pha
    lda kind_pace,y
    tay
    pla
    jsr walk_way
    ldx ai
@there:
    lda actor_wait,x
    bne @out
    ldy actor_kind,x
    lda away
    cmp kind_reach,y
    bcs @out
    lda kind_wait,y
    sta actor_wait,x
    lda #SHOOT_TICKS
    sta actor_shoot,x
    lda kind_shot,y
    jsr play_sfx
    lda kind_attack,y
    bne @fire
    lda kind_least,y    ; a bite
    jmp hurt_player
@fire:
    cmp #ATTACK_THROW
    bcs @throw
    jmp guard_fires
@throw:
    jmp launch
@out:
    rts
@distant:
    lda #255
    sta away
@unseen:
    ldx ai
    lda actor_state,x
    cmp #STATE_CHASE
    beq @hunting
    cmp #STATE_PATROL
    bne @out
    jmp patrol
@hunting:
    ; it waits, and opens a shut door that stands between
    lda away
    cmp #255
    beq @out
    jsr sight
    ldy blocking_door
    bmi @out
    jmp open_door_y
; It has noticed the player.
alert:
    lda actor_state,x
    cmp #STATE_CHASE
    beq @known
    tya
    pha
    ldy actor_kind,x
    lda kind_alert,y
    jsr play_sfx
    pla
    tay
@known:
    lda #STATE_CHASE
    sta actor_state,x
    rts

; From actor X to the player: ox, oz, ax8, az8, away and bearing.
offset:
    sec
    lda px
    sbc actor_xl,x
    sta ox
    lda px+1
    sbc actor_xh,x
    sta ox+1
    sec
    lda pz
    sbc actor_zl,x
    sta oz
    lda pz+1
    sbc actor_zh,x
    sta oz+1
    lda ox
    sta val
    lda ox+1
    sta val+1
    jsr eighth
    sta ax8
    lda oz
    sta val
    lda oz+1
    sta val+1
    jsr eighth
    sta az8
    ; the longer side and three eighths of the shorter
    lda ax8
    cmp az8
    bcs @x
    lda az8
    ldy ax8
    jmp @longer
@x:
    ldy az8
@longer:
    sta tmp
    cmp #255
    beq @far
    tya
    lsr
    lsr
    sta tmp+1
    tya
    lsr
    lsr
    lsr
    clc
    adc tmp+1
    adc tmp
    bcc @have
@far:
    lda #255
@have:
    sta away
    ; the direction: how steep, then which quarter
    ldy #0
    lda ax8
    ora az8
    beq @flat
    jsr steepness
@flat:
    lda ox+1
    bmi @west
    lda oz+1
    bmi @northeast
    sty bearing
    rts
@northeast:
    tya
    beq @set
    eor #$ff
    clc
    adc #17
@set:
    and #15
    sta bearing
    rts
@west:
    lda oz+1
    bmi @northwest
    sty tmp
    lda #8
    sec
    sbc tmp
    sta bearing
    rts
@northwest:
    tya
    clc
    adc #8
    sta bearing
    rts

; |val| / 8, at most 255.
eighth:
    lda val+1
    bpl @positive
    sec
    lda #0
    sbc val
    sta val
    lda #0
    sbc val+1
    sta val+1
@positive:
    lda val+1
    cmp #8
    bcs @most
    ldy #3
@halve:
    lsr val+1
    ror val
    dey
    bne @halve
    lda val
    rts
@most:
    lda #255
    rts

; Y: 0 to 4 sixteenths away from the x axis towards the z axis, for ax8 along x and az8 along z: how far the two
; are apart in steepness at 11, 34, 56 and 79 degrees is as z*5 to x, z*3 to x*2, z*2 to x*3 and z to x*5.
steepness:
    ldy #0
    lda az8             ; z * 5 < x
    cmp #52
    bcs @one
    asl
    asl
    adc az8
    cmp ax8
    bcc @found
@one:                   ; z * 3 < x * 2
    iny
    lda ax8
    asl
    sta tmp
    lda #0
    rol
    sta tmp+2
    lda az8
    asl
    sta tmp+1
    lda #0
    rol
    tax
    lda tmp+1
    clc
    adc az8
    sta tmp+1
    txa
    adc #0
    cmp tmp+2
    bne :+
    lda tmp+1
    cmp tmp
:   bcc @found
    iny                 ; z * 2 < x * 3
    lda tmp
    clc
    adc ax8
    sta tmp
    bcc :+
    inc tmp+2
:   lda az8
    asl
    sta tmp+1
    lda #0
    rol
    cmp tmp+2
    bne :+
    lda tmp+1
    cmp tmp
:   bcc @found
    iny                 ; z < x * 5
    lda ax8
    cmp #52
    bcs @found
    asl
    asl
    adc ax8
    sta tmp
    lda az8
    cmp tmp
    bcc @found
    iny
@found:
    ldx ai
    rts

; ---- moving ------------------------------------------------------------------

; Actor ai goes the way A at pace Y (0, 1, 2: 3, 8, 16 for each 50th), if where it would come to is free: all of
; the way or none of it, as wolf-core has it.
walk_way:
    sta tmp+2
    lda step_first,y
    sta pace_first
    clc
    adc tmp+2
    tay                 ; the step along x
    lda tmp+2
    clc
    adc #12             ; along z it is the cosine a quarter turn back
    and #15
    clc
    adc pace_first
    sta tmp+3           ; the step along z
    ldx ai
    lda actor_xl,x
    sta nx
    lda actor_xh,x
    sta nx+1
    lda actor_zl,x
    sta nz
    lda actor_zh,x
    sta nz+1
    sty tmp+2
    ldx ticks
@tick:
    ldy tmp+2
    lda step3x,y
    bpl @xp
    dec nx+1
@xp:
    clc
    adc nx
    sta nx
    bcc @z
    inc nx+1
@z:
    ldy tmp+3
    lda step3x,y
    bpl @zp
    dec nz+1
@zp:
    clc
    adc nz
    sta nz
    bcc @stepped
    inc nz+1
@stepped:
    dex
    bne @tick
    ; the walls, doors and things, at its four corners
    ldx #3
@corner:
    lda nx
    clc
    adc actorxl,x
    lda nx+1
    adc actorxh,x
    pha
    lda nz
    clc
    adc actorzl,x
    lda nz+1
    adc actorzh,x
    tay
    pla
    jsr solid
    bcc :+
    jsr bumped
    jmp @stuck
:   dex
    bpl @corner
    ; the player: not nearer than half a tile
    sec
    lda nx
    sbc px
    sta tmp
    lda nx+1
    sbc px+1
    ldy #128
    jsr within_y
    bcs @others
    sec
    lda nz
    sbc pz
    sta tmp
    lda nz+1
    sbc pz+1
    jsr within_y
    bcc @stuck
@others:
    ldx actor_last
@other:
    lda actor_xh,x      ; a tile off and more: no need to look closer
    sec
    sbc nx+1
    clc
    adc #1
    cmp #3
    bcs @next
    cpx ai
    beq @next
    lda actor_state,x
    cmp #STATE_DYING
    bcs @next
    sec
    lda nx
    sbc actor_xl,x
    sta tmp
    lda nx+1
    sbc actor_xh,x
    ldy #118
    jsr within_y
    bcs @next
    sec
    lda nz
    sbc actor_zl,x
    sta tmp
    lda nz+1
    sbc actor_zh,x
    jsr within_y
    bcc @stuck
@next:
    dex
    bpl @other
    ldx ai
    lda nx
    sta actor_xl,x
    lda nx+1
    sta actor_xh,x
    lda nz
    sta actor_zl,x
    lda nz+1
    sta actor_zh,x
    lda #1
    sta actor_moved,x
    lda actor_walk,x
    clc
    adc ticks
    sta actor_walk,x
@stuck:
    ldx ai
    rts
actorxl: .byte <-61, 61, <-61, 61
actorxh: .byte $ff, 0, $ff, 0
actorzl: .byte <-61, <-61, 61, 61
actorzh: .byte $ff, $ff, 0, 0

; Carry clear if the signed difference A:tmp is less than Y either way. Keeps X and Y.
within_y:
    cmp #0
    bne @minus
    cpy tmp             ; carry clear if tmp > Y
    bcc @far
    beq @far
    clc
    rts
@minus:
    cmp #$ff
    bne @far
    tya
    clc
    adc tmp             ; carry set if -tmp <= Y
    bcc @far
    beq @far
    clc
    rts
@far:
    sec
    rts

; On its round: it turns at the middle of a turning place and walks on.
patrol:
    ; the turning places of its row
    ldy actor_zh,x
    lda turn_row+1,y
    sta tmp
    lda turn_row,y
    tay
@turn:
    cpy tmp
    bcs @go
    lda turn_x,y
    cmp actor_xh,x
    beq @here
    iny
    bne @turn
@rest:
    rts
@here:
    lda turn_face,y
    cmp actor_face,x
    beq @go
    ; has it come to the middle?
    lda actor_face,x
    bne @south
    lda actor_xl,x
    bpl @go             ; east, not yet
    bmi @turning
@south:
    cmp #4
    bne @west
    lda actor_zl,x
    bpl @go
    bmi @turning
@west:
    cmp #8
    bne @north
    lda actor_xl,x
    cmp #129
    bcs @go
    bcc @turning
@north:
    lda actor_zl,x
    cmp #129
    bcs @go
@turning:
    lda turn_face,y
    sta actor_face,x
    lda #128
    sta actor_xl,x
    sta actor_zl,x
    bne @go
@go:
    ldy actor_kind,x
    lda kind_patrol,y
    tay
    ; within four tiles of the player, or at a slant: with all that walk_way looks out for
    lda actor_face,x
    and #3
    bne @near
    lda actor_xh,x
    sec
    sbc px+1
    clc
    adc #4
    cmp #9
    bcs @far
    lda actor_zh,x
    sec
    sbc pz+1
    clc
    adc #4
    cmp #9
    bcs @far
@near:
    lda actor_face,x
    jmp walk_way
@far:
    jmp patrol_far

; Farther off, where nobody can tell: straight on, stopped only by what is in the way just ahead. A floor can have
; seventy on their rounds, and walk_way for each would take most of the time there is. Y: the pace.
.segment "CODETOP"       ; there is room above the variables
patrol_far:
    lda paces,y
    sta m
    lda ticks
    jsr mul8            ; at most 8 * 16: a byte
    lda actor_xl,x
    sta nx
    lda actor_xh,x
    sta nx+1
    lda actor_zl,x
    sta nz
    lda actor_zh,x
    sta nz+1
    lda actor_face,x
    lsr
    lsr                 ; 0 east, 1 south, 2 west, 3 north
    beq @east
    cmp #2
    beq @west
    bcs @north
    clc
    lda nz
    adc prod
    sta nz
    bcc :+
    inc nz+1
:   clc
    lda nz
    adc #61
    lda nz+1
    adc #0
    tay
    lda nx+1
    jmp @look
@north:
    sec
    lda nz
    sbc prod
    sta nz
    bcs :+
    dec nz+1
:   sec
    lda nz
    sbc #61
    lda nz+1
    sbc #0
    tay
    lda nx+1
    jmp @look
@east:
    clc
    lda nx
    adc prod
    sta nx
    bcc :+
    inc nx+1
:   clc
    lda nx
    adc #61
    lda nx+1
    adc #0
    ldy nz+1
    jmp @look
@west:
    sec
    lda nx
    sbc prod
    sta nx
    bcs :+
    dec nx+1
:   sec
    lda nx
    sbc #61
    lda nx+1
    sbc #0
    ldy nz+1
@look:
    jsr solid
    ldx ai
    bcc :+
    jmp bumped
:   lda nx
    sta actor_xl,x
    lda nx+1
    sta actor_xh,x
    lda nz
    sta actor_zl,x
    lda nz+1
    sta actor_zh,x
    lda #1
    sta actor_moved,x
    lda actor_walk,x
    clc
    adc ticks
    sta actor_walk,x
    rts
paces: .byte 3, 8, 16, 11, 14
.code

; What follows lies below the program, where the screen was when the machine started.
.segment "CODEHI"

; Actor ai throws what its kind throws: a place among the actors for it, on its way towards where the player is.
launch:
    lda ox
    sta steps_x
    lda ox+1
    sta steps_x+1
    lda oz
    sta steps_z
    lda oz+1
    sta steps_z+1
    ldx ai
    ldy actor_kind,x
    lda kind_flight,y   ; no more than this either way for each 50th
    tay
@fine:
    lda steps_x
    sta tmp
    lda steps_x+1
    jsr within_y
    bcs @halve
    lda steps_z
    sta tmp
    lda steps_z+1
    jsr within_y
    bcc @place
@halve:
    lda steps_x+1
    cmp #$80
    ror steps_x+1
    ror steps_x
    lda steps_z+1
    cmp #$80
    ror steps_z+1
    ror steps_z
    jmp @fine
@place:
    ldx actor_last
    bmi @new
@find:
    lda actor_state,x
    cmp #STATE_GONE
    beq @found
    dex
    bpl @find
@new:
    ldx actors
    cpx #MAXACTORS
    bcs @full
    stx actor_last
    inc actors
@found:
    ldy ai
    lda actor_xl,y
    sta actor_xl,x
    lda actor_xh,y
    sta actor_xh,x
    lda actor_zl,y
    sta actor_zl,x
    lda actor_zh,y
    sta actor_zh,x
    lda actor_kind,y
    sta actor_kind,x
    lda #STATE_FLY
    sta actor_state,x
    lda steps_x
    sta actor_react,x   ; which here are its speed
    lda steps_z
    sta actor_wait,x
@full:
    rts

.segment "CODELOW"

; Thrown thing X, for the time gone, until it strikes the player, a wall or a door.
fly:
    lda ticks
    sta samples
    clc
    adc actor_walk,x
    sta actor_walk,x
@tick:
    ldy #0
    lda actor_react,x
    bpl :+
    dey
:   clc
    adc actor_xl,x
    sta actor_xl,x
    tya
    adc actor_xh,x
    sta actor_xh,x
    ldy #0
    lda actor_wait,x
    bpl :+
    dey
:   clc
    adc actor_zl,x
    sta actor_zl,x
    tya
    adc actor_zh,x
    sta actor_zh,x
    ; within six tenths of a tile of the player?
    sec
    lda actor_xl,x
    sbc px
    sta tmp
    lda actor_xh,x
    sbc px+1
    ldy #154
    jsr within_y
    bcs @past
    sec
    lda actor_zl,x
    sbc pz
    sta tmp
    lda actor_zh,x
    sbc pz+1
    jsr within_y
    bcs @past
    jsr @gone
    jsr random
    and #31
    ldy actor_kind,x
    clc
    adc kind_least,y
    jmp hurt_player
@past:
    lda actor_xh,x
    ldy actor_zh,x
    jsr solid
    bcs @gone
    dec samples
    bne @tick
    rts
@gone:
    lda #STATE_GONE
    sta actor_state,x
    lda #$80            ; a row no player is near
    sta actor_zh,x
    rts

; A ghost within eight tiles comes for the player, seen or not.
ghost:
    lda away
    cmp #255
    beq @out
    lda bearing
    sta actor_face,x
    ldy #1              ; a tile and a half a second
    jsr walk_way
    ldx ai
    lda away
    cmp #33             ; a tile
    bcs @out
    lda ticks
    asl
    adc ticks           ; three for each 50th
    jmp hurt_player
@out:
    rts

; Something at mp stopped actor X: a shut door without a lock opens.
bumped:
    ldy #0
    lda (mp),y
    bpl door_stays
    and #$7f
    tay
open_door_y:
    lda door_lock,y
    bne door_stays
    lda doorstate,y
    beq @open
    cmp #3
    bne door_stays
@open:
    lda #1
    sta doorstate,y
door_stays:
    rts

; The rest runs above the variables, where there is room.
.segment "CODEHI"

; ---- sight -------------------------------------------------------------------

; Is there a wall or a shut door between actor ai and the player (as offset left it)? Carry set if so, and
; blocking_door holds the door's number if it is one. The line is sampled at steps of no more than a fifth of a tile.
sight:
    ldx ai
    lda ox
    sta steps_x
    lda ox+1
    sta steps_x+1
    lda oz
    sta steps_z
    lda oz+1
    sta steps_z+1
    lda #1
    sta samples
    lda #$ff
    sta blocking_door
@fine:
    lda steps_x
    sta tmp
    lda steps_x+1
    ldy #52
    jsr within_y
    bcs @halve
    lda steps_z
    sta tmp
    lda steps_z+1
    jsr within_y
    bcc @walk
@halve:
    lda steps_x+1
    cmp #$80
    ror steps_x+1
    ror steps_x
    lda steps_z+1
    cmp #$80
    ror steps_z+1
    ror steps_z
    asl samples
    jmp @fine
@walk:
    lda actor_xl,x
    sta nx
    lda actor_xh,x
    sta nx+1
    lda actor_zl,x
    sta nz
    lda actor_zh,x
    sta nz+1
    ; The first sample's cell is looked at; after that a sample in the same cell as the last needs no look: it was
    ; open.
    dec samples
    jeq @clear
    clc
    lda nx
    adc steps_x
    sta nx
    lda nx+1
    adc steps_x+1
    sta nx+1
    clc
    lda nz
    adc steps_z
    sta nz
    lda nz+1
    adc steps_z+1
    sta nz+1
    bcc @cell           ; (either way)
    bcs @cell
@sample:
    dec samples
    jeq @clear
    ldy #0              ; counts the cell's coordinates that change
    clc
    lda nx
    adc steps_x
    sta nx
    lda nx+1
    adc steps_x+1
    cmp nx+1
    beq :+
    sta nx+1
    iny
:   clc
    lda nz
    adc steps_z
    sta nz
    lda nz+1
    adc steps_z+1
    cmp nz+1
    beq :+
    sta nz+1
    iny
:   dey
    bmi @sample
@cell:
    ; the cell
    lda nz+1
    lsr
    lsr
    clc
    adc #>map
    sta mp+1
    lda nz+1
    and #3
    lsr
    ror
    ror
    ora nx+1
    sta mp
    ldy #0
    lda (mp),y
    beq @sample
    bmi @door
    cmp #FIXTURE
    beq @sample
    sec
    rts
@door:
    and #$7f
    tay
    lda dooropen,y
    cmp #PASSABLE
    bcs @sample
    sty blocking_door
    sec
    rts
@clear:
    clc
    rts

; ---- harm --------------------------------------------------------------------

guard_fires:
    lda ax8
    cmp az8
    bcs @longer
    lda az8
@longer:
    ; whole tiles
    lsr
    lsr
    lsr
    lsr
    lsr
    sta tmp+1
    asl
    asl
    asl
    asl
    sta tmp
    jsr random
    sta tmp+2
    lda #160
    sec
    sbc tmp
    cmp tmp+2
    beq @miss
    bcc @miss
    ldx ai
    jsr random
    ldy tmp+1
    cpy #4
    bcs @far
    cpy #2
    bcs @middle
    lsr
    lsr
    jmp hurt_player
@middle:
    lsr
    lsr
    lsr
    jmp hurt_player
@far:
    lsr
    lsr
    lsr
    lsr
    jmp hurt_player
@miss:
    rts

; The player loses A.
hurt_player:
    cmp #0
    beq @none
    jsr soften
    lda leaving
    bne @none           ; the floor is done: nothing more happens to the player
    lda health
    beq @none
    lda #8
    sta flash
    lda #2
    sta $d020
    lda health
    sec
    sbc tmp
    beq @dead
    bcs @alive
@dead:
    lda #DEATH_TICKS
    sta dying
    lda #0
@alive:
    sta health
    jmp sfx_hurt
@none:
    rts

.code
; The player's shot lands on whoever is in the sights.
hit:
    ldx target
    cpx #NOBODY
    beq @none
    lda actor_state,x
    cmp #STATE_DYING
    bcc @there
@none:
    rts
@there:
    stx ai
    lda weapon
    bne @gun
    lda target_d        ; the knife reaches a tile and a half
    cmp #24
    bcs @none
    jsr random
    lsr
    lsr
    lsr
    lsr
    ldx ai
    bpl @noticed
@gun:
    ; from four tiles off, the farther the likelier a miss
    lda target_d
    cmp #64
    bcc @lands
    lsr
    lsr
    sta tmp
    lda target_d
    sec
    sbc tmp             ; three quarters of it
    sta tmp
    jsr random
    cmp tmp
    bcc @done
@lands:
    jsr random
    ldy target_d
    cpy #32
    bcs @farther
    lsr
    lsr
    jmp @dealt
@farther:
    sta m
    lda #43             ; a sixth
    jsr mul8
    lda prod+1
@dealt:
    ldx ai
    ldy actor_state,x
    cpy #STATE_CHASE
    beq @noticed
    asl                 ; twice as much for one who has not noticed
@noticed:
    sta tmp
    lda actor_health,x
    sec
    sbc tmp
    sta tmp+1
    lda actor_health_hi,x
    sbc #0
    bcc @kill
    sta tmp+2
    ora tmp+1
    beq @kill
    lda tmp+2
    sta actor_health_hi,x
    lda tmp+1
    sta actor_health,x
    jsr alert
    lda tmp
    beq @done
    ldy actor_kind,x
    lda kind_pain,y
    beq @done
    lda #PAIN_TICKS
    sta actor_pain,x
@done:
    rts
@kill:
    lda #0
    sta actor_health,x
    sta actor_health_hi,x
    sta actor_time,x
    lda #STATE_DYING
    sta actor_state,x
    lda #NOBODY
    sta target
    ldy actor_kind,x
    lda kind_scream,y
    jsr sfx_scream
    ldy actor_kind,x
    lda kind_score,y
    jsr add_score
    ldy actor_kind,x
    lda kind_drop,y
    beq @done
    cmp #3
    beq @key
    cmp #2
    bne @clip
    lda arsenal         ; the SS leaves their gun to one who has none like it
    cmp #2
    bcs @clip
    lda #6
    ldy gun_pic
    jmp drop_thing
@clip:
    lda #5
    ldy clip_pic
    jmp drop_thing
@key:
    lda #12
    ldy key_pic
    jmp drop_thing

.segment "CODEHI"
; Carry set if somebody stands in the sights.
sighted:
    lda target
    cmp #NOBODY
    beq @no
    sec
    rts
@no:
    clc
    rts

; Carry set if an actor stands within three quarters of a tile of door X, both ways. Keeps X.
actor_near_door:
    ldy actor_last
    bmi @none
@actor:
    lda actor_state,y
    cmp #STATE_DYING
    bcs @next
    sec
    lda actor_xl,y
    sbc #128
    sta tmp
    lda actor_xh,y
    sbc door_x,x
    sty tmp+2
    ldy #192
    jsr within_y
    ldy tmp+2
    bcs @next
    sec
    lda actor_zl,y
    sbc #128
    sta tmp
    lda actor_zh,y
    sbc door_z,x
    ldy #192
    jsr within_y
    ldy tmp+2
    bcc @yes
@next:
    dey
    bpl @actor
@none:
    clc
    rts
@yes:
    sec
    rts

; Carry set if somebody stands in the cell at mp. Keeps X; Y comes back 0, as push_try has it.
push_occupied:
    lda mp
    and #63
    sta tmp
    lda mp+1
    sec
    sbc #>map
    sta tmp+1
    lda mp
    asl
    rol tmp+1
    asl
    rol tmp+1           ; the row
    ldy actor_last
    bmi @none
@actor:
    lda actor_state,y
    cmp #STATE_DYING
    bcs @next
    lda actor_xh,y
    cmp tmp
    bne @next
    lda actor_zh,y
    cmp tmp+1
    bne @next
    ldy #0              ; as the caller left it
    sec
    rts
@next:
    dey
    bpl @actor
@none:
    ldy #0
    clc
    rts

; ---- in view -----------------------------------------------------------------

; Lists the actors in view with the things, and finds who is in the sights.
actors_in_view:
    lda #NOBODY
    sta target
    lda #255
    sta target_d
    lda flags
    and #32
    beq @there
    rts
@there:
    lda actor_last
    sta ai
    bpl @actor
    rts
@actor:
    ldx ai
    lda actor_xh,x
    sec
    sbc px+1
    clc
    adc #NEARBY
    cmp #2 * NEARBY + 1
    jcs @next
    lda actor_zh,x
    sec
    sbc pz+1
    clc
    adc #NEARBY
    cmp #2 * NEARBY + 1
    jcs @next
    ; depth = dx * cos + dz * sin
    lda #0
    sta depth
    sta depth+1
    sta side
    sta side+1
    sec
    lda actor_xl,x
    sbc px
    sta val
    lda actor_xh,x
    sbc px+1
    jsr magnitude
    sta tmp+2           ; 1: dx negative
    lda val
    sta steps_x
    lda val+1
    sta steps_x+1
    lda cx
    sta m
    jsr mul16
    lda tmp+2
    eor negx
    jsr add_depth
    ldx ai
    sec
    lda actor_zl,x
    sbc pz
    sta val
    lda actor_zh,x
    sbc pz+1
    jsr magnitude
    sta tmp+3
    lda cz
    sta m
    jsr mul16
    lda tmp+3
    eor negz
    jsr add_depth
    lda depth+1
    cmp #12             ; behind, or too far: in_view would say no
    jcs @next
    ; aside = dz * cos - dx * sin
    lda cx
    sta m
    jsr mul16
    lda tmp+3
    eor negx
    jsr add_side
    lda steps_x
    sta val
    lda steps_x+1
    sta val+1
    lda cz
    sta m
    jsr mul16
    lda tmp+2
    eor negz
    eor #1
    jsr add_side
    jsr in_view
    jcc @next
    sta dist16
    ; in the sights: near the middle, nearer than the wall there and than any other
    ldx ai
    lda actor_state,x
    cmp #STATE_DYING
    bcs @picture
    lda side+1
    beq @right
    cmp #$ff
    bne @picture
    lda side
    cmp #<-97
    bcc @picture
    bcs @middle
@right:
    lda side
    cmp #98
    bcs @picture
@middle:
    lda dist16
    cmp zbuf+19
    bcc @seen
    cmp zbuf+20
    bcs @picture
@seen:
    cmp target_d
    bcs @picture
    sta target_d
    stx target
@picture:
    ldx ai
    lda actor_state,x
    cmp #STATE_FLY
    bne @body
    ldy actor_kind,x
    lda actor_walk,x    ; two pictures, turn and turn about
    and #8
    beq :+
    lda kind_missile2,y
    jmp @list
:   lda kind_missile,y
    jmp @list
@body:
    jsr frame_of        ; 32 to a kind
    sta tmp
    ldx ai
    lda actor_kind,x
    asl
    asl
    asl
    asl
    asl
    ora tmp
    tay
    lda actor_pictures,y
@list:
    tay
    lda dist16
    jsr list_visible
@next:
    dec ai
    jpl @actor
    rts

; A:val is signed: val becomes its size, A 1 if it was negative.
magnitude:
    sta val+1
    cmp #$80
    bcc @positive
    sec
    lda #0
    sbc val
    sta val
    lda #0
    sbc val+1
    sta val+1
    lda #1
    rts
@positive:
    lda #0
    rts

; depth or side plus res, or minus it if A is 1. mul16 leaves val as it was.
add_depth:
    cmp #0
    bne @minus
    clc
    lda depth
    adc res
    sta depth
    lda depth+1
    adc res+1
    sta depth+1
    rts
@minus:
    sec
    lda depth
    sbc res
    sta depth
    lda depth+1
    sbc res+1
    sta depth+1
    rts
add_side:
    cmp #0
    bne @minus
    clc
    lda side
    adc res
    sta side
    lda side+1
    adc res+1
    sta side+1
    rts
@minus:
    sec
    lda side
    sbc res
    sta side
    lda side+1
    sbc res+1
    sta side+1
    rts

; A: which of its kind's pictures actor ai shows.
frame_of:
    ldx ai
    lda actor_state,x
    cmp #STATE_GHOST
    beq @alive
    cmp #STATE_DYING
    bcc @alive
    bne @dead
    lda actor_time,x
    cmp #9
    bcc @first
    cmp #18
    bcc @second
    lda #30
    rts
@second:
    lda #29
    rts
@first:
    lda #28
    rts
@dead:
    lda #31
    rts
@alive:
    lda actor_pain,x
    beq @nopain
    lda #24
    rts
@nopain:
    lda actor_shoot,x
    beq @noshot
    cmp #21
    bcs @aim
    cmp #11
    bcs @fire
    lda #27
    rts
@aim:
    lda #25
    rts
@fire:
    lda #26
    rts
@noshot:
    ; which of the eight views: 0 from the front, 2 when it looks to the viewer's left
    jsr offset
    ldx ai
    lda actor_face,x
    sec
    sbc bearing
    clc
    adc #1
    lsr
    and #7
    ldy actor_moved,x
    beq @stands
    clc
    adc #8
    ldy #16
    pha
    tya
    and actor_walk,x
    beq @step
    pla
    clc
    adc #8
    rts
@step:
    pla
@stands:
    rts
