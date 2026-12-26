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
    sta arsenal
    sta chosen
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
    lda floor           ; the floor as it was
    jmp load_floor
@over:
    lda #FE_OVER        ; the scores, and from the title a new game
    jsr front
    bcc :+              ; a saved game was taken up
    jmp load_floor
:   rts

.segment "BSS"
health: .res 1
ammo:   .res 1
lives:  .res 1
weapon: .res 1
score:  .res 3          ; six decimal digits, the lowest first
arsenal: .res 1         ; the best weapon the player has: 0 the knife to 3 the chain gun
chosen:  .res 1         ; and the one they last took, which comes back with new rounds
