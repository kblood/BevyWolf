; The player: the controls, walking, reaching for doors and secret walls.

; The stick, the left button with its fire, and the keys that walk: whichever is held counts.
input:
    lda $dc00
    eor #$ff
    and #$1f
    sta u
    lda buttons
    and #$10
    ora u
    sta u
    jsr walk_keys
    lda u
    and #4
    beq @noleft
    ldx steps
    beq @noleft
@l:
    lda angle
    sec
    sbc #TURN
    sta angle
    lda angle+1
    sbc #0
    and #3
    sta angle+1
    dex
    bne @l
@noleft:
    lda u
    and #8
    beq @noright
    ldx steps
    beq @noright
@r:
    lda angle
    clc
    adc #TURN
    sta angle
    lda angle+1
    adc #0
    and #3
    sta angle+1
    dex
    bne @r
@noright:
    lda u
    and #3
    beq @done
    and #2
    sta backwards
    ; one 50th at a time, so that nothing is walked through
    ldx steps
    beq @done
@move:
    txa
    pha
    jsr move
    pla
    tax
    dex
    bne @move
@done:
    rts

; The mouse: right and left turns, forward and back walks, as far as it has gone.
mouse:
    sei
    lda mouse_dx
    sta val
    lda mouse_dx+1
    sta val+1
    lda mouse_dy
    sta res
    lda mouse_dy+1
    sta res+1
    lda #0
    sta mouse_dx
    sta mouse_dx+1
    sta mouse_dy
    sta mouse_dy+1
    cli
    ; three steps of angle for each of the mouse's
    lda val
    asl
    tax
    lda val+1
    rol
    tay
    txa
    clc
    adc val
    sta val
    tya
    adc val+1
    sta val+1
    clc
    lda angle
    adc val
    sta angle
    lda angle+1
    adc val+1
    and #3
    sta angle+1
    ; eight 256ths of a tile for each step forward or back, at most 3/4 of a tile a picture
    lda #0
    sta backwards
    lda res+1
    bpl @ahead
    inc backwards
    lda #0
    sec
    sbc res
    sta res
    lda #0
    sbc res+1
    sta res+1
@ahead:
    lda res+1
    bne @far
    lda res
    cmp #24
    bcc @scale
@far:
    lda #24
@scale:
    asl
    asl
    asl
    sta farway
@step:
    lda farway
    beq @done
    cmp #WALK * 2
    bcc @last
    lda #WALK * 2
@last:
    sta pace
    lda farway
    sec
    sbc pace
    sta farway
    jsr move
    jmp @step
@done:
    rts

; cx, cz, negx, negz of the way the player looks.
looking:
    lda angle
    sta ray
    lda angle+1
    sta ray+1
    jmp direction

; One step of pace, ahead or, with backwards set, back.
move:
    jsr looking
    lda backwards
    beq @ahead
    lda negx
    eor #1
    sta negx
    lda negz
    eor #1
    sta negz
@ahead:
    lda pace
    sta m
    lda cx
    jsr mul8
    lda prod+1
    sta dist
    lda cz
    jsr mul8
    lda prod+1
    sta dist+1
    ; along x
    lda pz
    sta nz
    lda pz+1
    sta nz+1
    lda negx
    bne @west
    lda px
    clc
    adc dist
    sta nx
    lda px+1
    adc #0
    jmp @tryx
@west:
    lda px
    sec
    sbc dist
    sta nx
    lda px+1
    sbc #0
@tryx:
    sta nx+1
    jsr blocked
    bcs @z
    lda nx
    sta px
    lda nx+1
    sta px+1
@z:
    lda px
    sta nx
    lda px+1
    sta nx+1
    lda negz
    bne @north
    lda pz
    clc
    adc dist+1
    sta nz
    lda pz+1
    adc #0
    jmp @tryz
@north:
    lda pz
    sec
    sbc dist+1
    sta nz
    lda pz+1
    sbc #0
@tryz:
    sta nz+1
    jsr blocked
    bcs @done
    lda nz
    sta pz
    lda nz+1
    sta pz+1
@done:
    rts

; Looks up to a tile and a half ahead. Carry set if a wall or a door that cannot be walked through is there:
; mp is then at it, and nx+1, nz+1 are its cell.
reach:
    jsr looking
    lda cx
    lsr
    sta dist            ; half a tile along x and z
    lda cz
    lsr
    sta dist+1
    lda px
    sta nx
    lda px+1
    sta nx+1
    lda pz
    sta nz
    lda pz+1
    sta nz+1
    lda #3
    sta m
@probe:
    lda negx
    bne @west
    lda nx
    clc
    adc dist
    sta nx
    lda nx+1
    adc #0
    jmp @x
@west:
    lda nx
    sec
    sbc dist
    sta nx
    lda nx+1
    sbc #0
@x:
    sta nx+1
    lda negz
    bne @north
    lda nz
    clc
    adc dist+1
    sta nz
    lda nz+1
    adc #0
    jmp @z
@north:
    lda nz
    sec
    sbc dist+1
    sta nz
    lda nz+1
    sbc #0
@z:
    sta nz+1
    ldy nz+1
    lda nx+1
    jsr solid           ; leaves mp at the tile
    bcc @on
    ldy #0
    lda (mp),y
    cmp #FIXTURE        ; neither opens nor pushes
    beq @on
    sec                 ; the comparison has spoilt it
    rts
@on:
    dec m
    bne @probe
    clc
@found:
    rts

; The space bar: opens or closes a door, or pushes at a wall.
use:
    jsr try_switch
    bcs @done
    jsr reach_door
    bcc @nothing
    ldy #0
    lda (mp),y
    bpl @wall
    and #$7f
    tax
    lda door_lock,x
    beq @unlocked
    and keys
    beq @locked
@unlocked:
    lda doorstate,x
    cmp #2
    bne @open
    jsr near
    bcs @done
    lda #3
    sta doorstate,x
    lda #SND_CLOSE
    jmp play_sfx
@open:
    cmp #1
    beq @done
    lda #1
    sta doorstate,x
    lda #SND_OPEN
    jmp play_sfx
@locked:
    lda #SND_NOWAY
    jmp play_sfx
@nothing:
    lda #SND_NOTHING
    jmp play_sfx
@done:
    rts
@wall:
    jmp push_try

; The fire button: the same, but it only opens.
use_open:
    ldy #0
    lda (mp),y
    bpl @wall
    and #$7f
    tax
    lda door_lock,x
    beq @unlocked
    and keys
    beq @locked
@unlocked:
    lda doorstate,x
    cmp #1
    beq @done
    cmp #2
    beq @done
    lda #1
    sta doorstate,x
    lda #SND_OPEN
    jmp play_sfx
@locked:
    lda #SND_NOWAY
    jmp play_sfx
@done:
    rts
@wall:
    jmp push_try

; Like reach, but an open door counts too: for the space bar, which closes it.
reach_door:
    lda #1
    sta wantdoor
    jsr reach
    lda #0
    sta wantdoor
    rts
