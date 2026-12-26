; Doors.

doors:
    lda ticks
    beq @done
    asl
    sta tmp+1
    asl
    clc
    adc tmp+1
    sta tmp+1           ; six for each 50th
    ldx door_last
    bmi @done
@door:
    lda doorstate,x
    beq @next
    cmp #1
    bne @notopening
    lda dooropen,x
    clc
    adc tmp+1
    bcc @store
    lda #2
    sta doorstate,x
    lda #214            ; a little over four seconds
    sta doortime,x
    lda #255
@store:
    sta dooropen,x
    jmp @next
@notopening:
    cmp #2
    bne @closing
    lda doortime,x
    sec
    sbc ticks
    bcs @wait
    lda #0
@wait:
    sta doortime,x
    bne @next
    jsr near
    bcs @next
    jsr actor_near_door
    bcs @next
    lda #3
    sta doorstate,x
    lda #SND_CLOSE
    jsr sfx_door
    jmp @next
@closing:
    jsr actor_near_door
    bcs @again
    jsr near
    bcc @close
@again:
    lda #1
    sta doorstate,x
    bne @next
@close:
    lda dooropen,x
    sec
    sbc tmp+1
    bcs @keep
    lda #0
    sta doorstate,x
@keep:
    sta dooropen,x
@next:
    dex
    bpl @door
@done:
    rts

; Carry set if the player is within three quarters of a tile of door X, both ways.
near:
    lda px
    sec
    sbc #128
    sta tmp+2
    lda px+1
    sbc door_x,x
    jsr @within
    bcc @far
    lda pz
    sec
    sbc #128
    sta tmp+2
    lda pz+1
    sbc door_z,x
@within:
    ; A:tmp+2 is the signed distance to the middle of the door
    cmp #0
    bne @minus
    lda tmp+2
    cmp #192
    bcc @yes
@far:
    clc
    rts
@minus:
    cmp #$ff
    bne @far
    lda tmp+2
    cmp #65
    bcc @far
@yes:
    sec
    rts
