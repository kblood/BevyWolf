; Sound and music on the SID, from the raster interrupt, once in every 50th of a second. The data is made by
; convert/src/sound.rs and read where it lies on the cartridge.
;
; Music has the three voices. A sound effect takes the third for as long as it lasts: the track's third voice goes on
; unheard. Resume a sustained pitched note when the effect ends.

SID      = $d400
SFX      = SID + 14     ; the third voice

; the sounds, by their numbers in the game files
SND_NOWAY     = 6
SND_PLAYERDIE = 9
SND_DOGDEATH  = 10
SND_GATLING   = 11
SND_GETKEY    = 12
SND_HURT      = 16
SND_OPEN      = 18
SND_CLOSE     = 19
SND_NOTHING   = 20
SND_KNIFE     = 23
SND_PISTOL    = 24
SND_MGUN      = 26
SND_GETMGUN   = 30
SND_GETAMMO   = 31
SND_HEALTH1   = 33
SND_HEALTH2   = 34
SND_BONUS1    = 35
SND_GETCHAIN  = 38
SND_LEVELDONE = 40
SND_ENDBONUS1 = 42
SND_ENDBONUS2 = 43
SND_ONEUP     = 44
SND_BONUS4    = 45
SND_PUSHWALL  = 46
SND_NOBONUS   = 47
SND_PERCENT   = 48
SND_MOVE      = 4       ; in the menus
SND_MOVE1     = 5
SND_SELECT    = 32
SND_BACK      = 39

SOUNDS = 87
SONGS = 27
; the tracks the menus play
SONG_TITLE    = 7
SONG_MENU     = 14
SONG_SCORES   = 23
SONG_TALLY    = 16
SONG_VICTORY  = 13

.segment "BSS"
fx_on:     .res 1
tunes_on:  .res 1
song:      .res 1       ; which plays, $ff none
song_bank: .res 1       ; 0: none
snd_start: .res 6       ; where each voice begins, low bytes and then high
m_lo:      .res 3       ; where it is
m_hi:      .res 3
m_back_lo: .res 3       ; where it goes back to after a passage said before
m_back_hi: .res 3
m_left:    .res 3       ; how much of that passage is left
m_wait:    .res 3
m_note:    .res 3       ; current pitch, $ff for a rest
m_wave:    .res 3       ; the control register of its instrument
m_instr:   .res 3
sfx_prio:  .res 1       ; 0: no effect is playing
sfx_bank:  .res 1
sfx_wait:  .res 1

.segment "XHELP"
.import __PAINT_RUN__, __PAINT_SIZE__, __XHELP_RUN__
.assert __PAINT_RUN__ + __PAINT_SIZE__ <= __XHELP_RUN__, lderror, "the painters have grown into the sound's helpers"

sound_reset:
    ldx #$18
    lda #0
@all:
    sta SID,x
    dex
    bpl @all
    sta song_bank
    sta sfx_prio
    lda #$0f
    sta SID+$18
    lda #$ff
    sta song
    lda #1
    sta fx_on
    sta tunes_on
    rts

; Everything quiet: while a floor loads and interrupts are off.
sound_hush:
    lda #0
    sta SID+4
    sta SID+11
    sta SID+18
    sta sfx_prio
    rts

; The player's health is now A: cries out, or for the last time. Keeps X.
sfx_hurt:
    cmp #0
    bne @alive
    lda #SND_PLAYERDIE
    jmp play_sfx
@alive:
    lda #SND_HURT
    jmp play_sfx

; What thing X gives, for the sound of taking it. Keeps X.
sfx_give:
    ldy ln_give,x
    lda give_sound,y
    jmp play_sfx

sfx_weapon:
    ldy weapon
    lda weapon_sound,y
    jmp play_sfx

; Sound A of one who dies: a guard has five to choose from. Keeps X.
sfx_scream:
    cmp #SND_SCREAM
    bne @play
    jsr random
    and #7
    tay
    lda screams,y
@play:
    jmp play_sfx

; Sound A of door X, if it is near enough to be heard. Keeps X.
sfx_door:
    sta snp+2
    lda door_x,x
    sec
    sbc px+1
    clc
    adc #6
    cmp #13
    bcs @far
    lda door_z,x
    sec
    sbc pz+1
    clc
    adc #6
    cmp #13
    bcs @far
    lda snp+2
    jmp play_sfx
@far:
    rts

SND_SCREAM = 29
screams:      .byte 29, 22, 73, 74, 77, 29, 22, 73
weapon_sound: .byte SND_KNIFE, SND_PISTOL, SND_MGUN, SND_GATLING
; 1 to 3 food, 4 and 5 rounds, 6 the machine gun, 7 to 10 treasure, 11 a life, 12 and 13 keys, 14 the way out,
; 15 the chain gun, 16 what is left of somebody
give_sound:
    .byte $ff, SND_HEALTH1, SND_HEALTH2, SND_HEALTH2, SND_GETAMMO, SND_GETAMMO, SND_GETMGUN
    .byte SND_BONUS1, 36, 37, SND_BONUS4, SND_ONEUP, SND_GETKEY, SND_GETKEY, $ff, SND_GETCHAIN, 61

sid_voice: .byte 0, 7, 14
; the SID's numbers for the twelve pitches of the highest octave a track uses, on a PAL machine
pitch_lo: .lobytes 35642, 37762, 40007, 42386, 44907, 47577, 50406, 53403, 56579, 59943, 63508, 65535, 33643
pitch_hi: .hibytes 35642, 37762, 40007, 42386, 44907, 47577, 50406, 53403, 56579, 59943, 63508, 65535, 33643
.segment "XSND"

; mbase and mz at entry A of the table at the start of the sounds, X bytes to an entry, after `skip` bytes: A the bank.
; The cartridge is left switched in. Keeps X.
.macro table_entry skip, size
    sta snp
    lda #0
    sta snp+1
    lda snp
    asl
    rol snp+1
.if size = 4
    asl
    rol snp+1
.else
    clc
    adc snp
    bcc :+
    inc snp+1
:
.endif
    clc
    adc #<(SOUNDS_AT + skip)
    sta snp
    lda snp+1
    adc #>(SOUNDS_AT + skip)
    sta snp+1
    lda #SOUNDS_BANK
    sta BANKREG
    lda #$37
    sta $01
.endmacro

; Track A from its beginning; if it is playing already it goes on. Keeps nothing.
play_song:
    cmp song
    bne :+
    rts
:   php
    sei
    sta song
    pha
    lda #0
    sta song_bank
    sta SID+4
    sta SID+11
    sta SID+18
    pla
    ldy tunes_on
    beq @done
    table_entry 0, 3
    ldy #1
    lda (snp),y
    sta mbase
    iny
    lda (snp),y
    sta mbase+1
    ldy #0
    lda (snp),y
    beq @none
    sta song_bank
    sta BANKREG
    ; the three offsets lie after the instruments
    lda (mbase),y
    asl
    asl
    clc
    adc #1
    tay
    ldx #0
@voice:
    clc
    lda (mbase),y
    adc mbase
    sta m_lo,x
    sta snd_start,x
    iny
    lda (mbase),y
    adc mbase+1
    sta m_hi,x
    sta snd_start+3,x
    iny
    lda #0
    sta m_left,x
    sta m_wave,x
    sta m_instr,x
    lda #1
    sta m_wait,x
    inx
    cpx #3
    bne @voice
@none:
    lda #$35
    sta $01
    lda rombank
    sta BANKREG
@done:
    plp
    rts

; Effect A, unless a more important one is playing. Keeps X and Y.
play_sfx:
    cmp #SOUNDS
    bcs @none
    php
    sei
    sty snp+2
    ldy fx_on
    beq @quiet
    ldy snp+2
    sta snp+2
    txa
    pha
    tya
    pha
    lda $01
    pha
    lda snp+2
    table_entry SONGS * 3, 4
    ldy #0
    lda (snp),y
    beq @out
    ldy #3
    lda (snp),y
    bne :+
    lda #1
:   cmp sfx_prio
    bcc @out
    sta sfx_prio
    ldy #0
    lda (snp),y
    sta sfx_bank
    iny
    lda (snp),y
    sta fz
    iny
    lda (snp),y
    sta fz+1
    lda #1
    sta sfx_wait
    lda #0
    sta SFX+4           ; the gate shut until the first order, so that it strikes again
@out:
    pla
    sta $01
    lda rombank
    sta BANKREG
    pla
    tay
    pla
    tax
    plp
    rts
@quiet:
    ldy snp+2
    plp
@none:
    rts

; From the interrupt, with $01 = $35. Keeps nothing.
sound_tick:
    lda song_bank
    beq @effect
    sta BANKREG
    lda #$37
    sta $01
    ldx #2
@voice:
    dec m_wait,x
    bne @next
    jsr fetch
@next:
    dex
    bpl @voice
@effect:
    lda sfx_prio
    beq @out
    dec sfx_wait
    bne @out
    lda sfx_bank
    sta BANKREG
    lda #$37
    sta $01
    jsr effect
@out:
    lda #$35
    sta $01
    lda rombank
    sta BANKREG
    rts

; The next order of the effect.
effect:
    ldy #0
    lda (fz),y
    beq @end
    sta snp+2
    and #63
    sta sfx_wait
    iny
    bit snp+2
    bvc @nofreq
    lda (fz),y
    sta SFX
    iny
    lda (fz),y
    sta SFX+1
    iny
@nofreq:
    bit snp+2
    bpl @done
    lda (fz),y          ; wave and gate
    sta snp+2
    iny
    lda (fz),y          ; attack and release
    tax
    and #$f0
    sta SFX+5
    txa
    and #$0f
    ora #$f0
    sta SFX+6
    iny
    lda snp+2
    and #$40
    beq @nowidth
    lda (fz),y
    sta SFX+3
    lda #0
    sta SFX+2
    iny
@nowidth:
    lda snp+2
    sta SFX+4
@done:
    tya
    clc
    adc fz
    sta fz
    bcc @same
    inc fz+1
@same:
    rts
@end:
    sta sfx_prio
    sta SFX+4
    ; the track's third voice gets its instrument back
    lda song_bank
    beq @same
    sta BANKREG
    ldx #2
    jmp resume_music

.segment "CODEHI"
resume_music:
    jsr instrument
    lda m_wait+2
    cmp #3              ; avoid a click just before the next order
    bcc @done
    lda m_wave+2
    bmi @done           ; do not replay a drum attack
    lda m_note+2
    bpl sid_pitch_entry
@done:
    rts
sid_pitch_entry:
    jmp sid_pitch

.segment "XSND"
; The next orders of the track's voice X, up to a note or a rest. Keeps X.
fetch:
    lda m_lo,x
    sta snp
    lda m_hi,x
    sta snp+1
@next:
    ldy #0
    lda (snp),y
    bpl @sound
    cmp #$c0
    bcc @instr
    cmp #$ff
    beq @again
    ; a passage said before: where, how many orders
    lda snp
    clc
    adc #4
    sta m_back_lo,x
    lda snp+1
    adc #0
    sta m_back_hi,x
    ldy #3
    lda (snp),y
    sta m_left,x
    dey
    lda (snp),y
    pha
    dey
    lda (snp),y
    clc
    adc mbase
    sta snp
    pla
    adc mbase+1
    sta snp+1
    jmp @next
@again:
    lda snd_start,x
    sta snp
    lda snd_start+3,x
    sta snp+1
    jmp @next
@instr:
    and #$3f
    sta m_instr,x
    jsr instrument
    lda #1
    jsr step
    jmp @next
@sound:
    cmp #$60
    bcs @rest
    pha
    iny
    lda (snp),y
    sta m_wait,x
    pla
    sta m_note,x
    cpx #2
    bne @note
    ldy sfx_prio
    bne @unheard
@note:
    jsr sid_pitch
@unheard:
    lda #2
    jsr step
    jmp @done
@rest:
    sbc #$5f
    sta m_wait,x
    lda #$ff
    sta m_note,x
    cpx #2
    bne @shut
    lda sfx_prio
    bne @quietrest
@shut:
    ldy sid_voice,x
    lda m_wave,x
    sta SID+4,y
@quietrest:
    lda #1
    jsr step
@done:
    lda snp
    sta m_lo,x
    lda snp+1
    sta m_hi,x
    rts

.segment "CODEHI"
sid_pitch:
    ; the octave is how far the note of the top one is halved
    ldy #7
@octave:
    cmp #12
    bcc @semitone
    sbc #12
    dey
    bne @octave
@semitone:
    ; B7 exceeds the SID range. For B0..B6 start at B6 instead of halving a clipped B7.
    cmp #11
    bne @ready
    cpy #0
    beq @ready
    dey
    lda #12
@ready:
    jmp set_pitch

.segment "XSND"
set_pitch:
    stx snp+2
    tax
    lda pitch_lo,x
    sta fz_tmp
    lda pitch_hi,x
    cpy #0
    beq @set
@halve:
    lsr
    ror fz_tmp
    dey
    bne @halve
@set:
    ldx snp+2
    ldy sid_voice,x
    sta SID+1,y
    lda fz_tmp
    sta SID,y
    lda m_wave,x
    ora #1
    sta SID+4,y
    rts

; Past an order of A bytes; at the end of a passage, back to where it was referred to.
step:
    clc
    adc snp
    sta snp
    bcc :+
    inc snp+1
:   lda m_left,x
    beq @done
    dec m_left,x
    bne @done
    lda m_back_lo,x
    sta snp
    lda m_back_hi,x
    sta snp+1
@done:
    rts

; The instrument of voice X: kept, and set unless an effect has the voice. Keeps X.
instrument:
    lda m_instr,x
    asl
    asl
    tay
    iny
    lda (mbase),y
    sta m_wave,x
    cpx #2
    bne @set
    lda sfx_prio
    bne @done
@set:
    iny
    lda (mbase),y
    pha
    iny
    lda (mbase),y
    pha
    iny
    lda (mbase),y
    ldy sid_voice,x
    sta SID+3,y
    lda #0
    sta SID+2,y
    pla
    sta SID+6,y
    pla
    sta SID+5,y
@done:
    rts

.code
