; The player's start, death and new start.

; A new game: health, ammunition, lives and score.
player_reset:
    lda #3
    sta lives
    lda #0
    sta score
    sta score+1
    sta score+2
    lda #$04            ; another life at 40,000 points
    sta next_life
; What a death takes: health, ammunition and weapon.
player_again:
    lda #100
    sta health
    lda #8
    sta ammo
    lda #1
    sta weapon
    rts

; The player is dead: after a while the floor starts again, with one life less, or with none left a new game.
lying_dead:
    lda dying
    sec
    sbc ticks
    bcc @up
    beq @up
    sta dying
    rts
@up:
    lda lives
    beq @over
    dec lives
    jsr player_again
    jmp floor_again
@over:
    jsr player_reset

; The floor as it was: the player at its start, doors shut, walls back, everything and everybody there again.
floor_again:
    jsr push_undo
    jsr push_reset
    lda #$ff
    sta castfor+1       ; a wall may be back where it was: cast again
    lda #0
    ldx #63
@door:
    sta doorstate,x
    sta dooropen,x
    dex
    bpl @door
    ldx #79
    lda #$ff
@old:
    sta oldp,x
    sta oldt,x
    dex
    bpl @old
    lda #<START_X
    sta px
    lda #>START_X
    sta px+1
    lda #<START_Z
    sta pz
    lda #>START_Z
    sta pz+1
    lda #<START_ANGLE
    sta angle
    lda #>START_ANGLE
    sta angle+1
    lda #IDLE
    sta gun_time
    jsr things_reset
    jmp actors_reset

.segment "BSS"
health: .res 1
ammo:   .res 1
lives:  .res 1
weapon: .res 1
score:  .res 3          ; six decimal digits, the lowest first
