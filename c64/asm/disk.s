SAVE_VERSION = 2        ; of a saved game: its second form, with the weapons had and chosen
; Saved games and high scores on a disk in drive 8, by way of the KERNAL. Part of the front end's overlay (front.s).
;
; While the disk is spoken to, the processor port shows the KERNAL and not the cartridge ($36, so this code at $A000 is
; still RAM), the raster interrupt is off, and the zero page from $90 up, which the game uses too, is put aside.
;
; A saved game is "SAVE0" to "SAVE2": B, W, 1, floor, difficulty, and then what a floor does not bring with it from the
; cartridge (the table "state"), as pairs of a count and a byte, ended by a count of nought. It is loaded by loading
; the floor as usual and laying the state over it, so nothing has to be held in memory meanwhile. "SCORES" is B, W and
; the table.

SETLFS = $ffba
SETNAM = $ffbd
OPEN   = $ffc0
CLOSE  = $ffc3
CHKIN  = $ffc6
CHKOUT = $ffc9
CLRCHN = $ffcc
CHRIN  = $ffcf
CHROUT = $ffd2
CLALL  = $ffe7
READST = $ffb7

KERNAL_ZP = $90

; Ready to speak to the drive. Carry set if there is none.
disk_begin:
    sei
    lda #0
    sta $d01a
    sta $d015
    jsr sound_hush
    ldx #$100 - KERNAL_ZP - 1
@aside:
    lda KERNAL_ZP,x
    sta zp_keep,x
    lda #0
    sta KERNAL_ZP,x
    dex
    bpl @aside
    lda #3
    sta $9a             ; output to the screen, which nothing is sent to
    lda #$36
    sta $01
    jsr CLALL
    ; the command channel, asked to look at the disk
    lda #2
    ldx #<look
    ldy #>look
    jsr SETNAM
    lda #15
    ldx #8
    ldy #15
    jsr SETLFS
    jsr OPEN
    bcs @none
    jsr READST
    and #$80
    bne @none
    jsr status
    bne @none
    clc
    rts
@none:
    jsr disk_end
    sec
    rts

disk_end:
    jsr CLRCHN
    lda #15
    jsr CLOSE
    jsr CLALL
    sei
    lda #$35
    sta $01
    ldx #$100 - KERNAL_ZP - 1
@back:
    lda zp_keep,x
    sta KERNAL_ZP,x
    dex
    bpl @back
    lda #1
    sta $d019
    sta $d01a
    cli
    rts

; What the drive says of the last thing asked of it. Z set if all was well.
status:
    ldx #15
    jsr CHKIN
    jsr CHRIN
    sta said
    jsr CHRIN
    sta said+1
@rest:
    jsr READST
    bne @done
    jsr CHRIN
    cmp #13
    bne @rest
@done:
    jsr CLRCHN
    lda said
    cmp #'0'
    bne @bad
    lda said+1
    cmp #'2'            ; 00, or 01: files scratched
    bcs @bad
    lda #0
    rts
@bad:
    lda #1
    rts

; The file whose name is in `name`, X letters of it, on channel 2. Z set if it is open.
open_file:
    txa
    ldx #<name
    ldy #>name
    jsr SETNAM
    lda #2
    ldx #8
    ldy #2
    jsr SETLFS
    jsr OPEN
    jsr status
    rts

close_file:
    jsr CLRCHN
    lda #2
    jmp CLOSE

; name: "SAVEn,S," and A, which is R or W. X: how long.
save_name:
    pha
    ldx #7
:   lda save_letters,x
    sta name,x
    dex
    bpl :-
    lda slot_
    ora #'0'
    sta name+4
    pla
    sta name+8
    ldx #9
    rts

scores_name:
    pha
    ldx #8
:   lda scores_letters,x
    sta name,x
    dex
    bpl :-
    pla
    sta name+9
    ldx #10
    rts

; Whatever is under the name in `name` is removed: "S0:" and the name up to its first comma.
scratch:
    ldx #15
    jsr CHKOUT
    lda #'S'
    jsr CHROUT
    lda #'0'
    jsr CHROUT
    lda #':'
    jsr CHROUT
    lda #0
    sta at
@letter:
    ldx at
    lda name,x
    cmp #','
    beq @end
    jsr CHROUT
    inc at
    bne @letter
@end:
    jsr CLRCHN
    jmp status

; ---- the state ------------------------------------------------------------------

state:
    .word px, 6
    .word health, 9             ; health, ammunition, lives, weapon, score, arsenal, chosen
    .word keys, 1
    .word next_life, 1
    .word got_treasure, 4       ; and the floor's time
    .word doorstate, 3 * 64
    .word push_on, push_num + 1 - push_on
    .word taken, changed + 1 - taken
    .word actors, 2
    .word seed, 2
    .word actor_xl, 16 * MAXACTORS
    .word map, $1000
STATE_END = * - state

; res and tmp: the next stretch. Carry set when there is none.
next_stretch:
    ldx stretch
    cpx #STATE_END
    bcs @done
    lda state,x
    sta res
    lda state+1,x
    sta res+1
    lda state+2,x
    sta tmp
    lda state+3,x
    sta tmp+1
    inx
    inx
    inx
    inx
    stx stretch
    clc
@done:
    rts

; res on, tmp down. Z set when the stretch is used up.
step_on:
    inc res
    bne :+
    inc res+1
:   lda tmp
    bne :+
    dec tmp+1
:   dec tmp
    lda tmp
    ora tmp+1
    rts

; Channel 2 is the output.
put_state:
    lda #0
    sta stretch
    sta run_count
@stretch:
    jsr next_stretch
    bcs @end
@byte:
    lda #$35            ; the map and the actors lie under the KERNAL
    sta $01
    ldy #0
    lda (res),y
    ldy #$36
    sty $01
    ldx run_count
    beq @new
    cpx #255
    beq @flush
    cmp run_value
    bne @flush
    inc run_count
    bne @on
@flush:
    pha
    jsr flush_run
    pla
@new:
    sta run_value
    lda #1
    sta run_count
@on:
    jsr step_on
    bne @byte
    beq @stretch
@end:
    jsr flush_run
    lda #0
    jmp CHROUT

flush_run:
    lda run_count
    beq @done
    jsr CHROUT
    lda run_value
    jsr CHROUT
@done:
    rts

; Channel 2 is the input, behind the header.
get_state:
    lda #0
    sta stretch
    sta run_count
@stretch:
    jsr next_stretch
    bcs @done
@byte:
    lda run_count
    bne @have
    jsr CHRIN
    sta run_count
    cmp #0
    beq @done           ; the file is shorter than it should be
    jsr CHRIN
    sta run_value
@have:
    dec run_count
    ldy #0
    lda run_value
    sta (res),y         ; writing goes to the RAM, whatever is seen there
    jsr step_on
    bne @byte
    beq @stretch
@done:
    rts

; ---- a saved game -------------------------------------------------------------

; The game into slot slot_. Carry set if the disk did not take it.
save_game:
    jsr disk_begin
    bcs @failed
    lda #'W'
    jsr save_name
    jsr scratch         ; what was there is in the way; that nothing was there is no harm
    lda #'W'
    jsr save_name
    jsr open_file
    bne @bad
    ldx #2
    jsr CHKOUT
    lda #'B'
    jsr CHROUT
    lda #'W'
    jsr CHROUT
    lda #SAVE_VERSION
    jsr CHROUT
    lda floor
    jsr CHROUT
    lda skill
    jsr CHROUT
    jsr put_state
    jsr close_file
    jsr status          ; a full disk says so only now
    bne @late
    jsr disk_end
    clc
    rts
@bad:
    jsr close_file
@late:
    jsr disk_end
@failed:
    sec
    rts

; Opens slot slot_ and reads its header into head. Carry set if there is no game there.
open_save:
    lda #'R'
    jsr save_name
    jsr open_file
    bne @no
    ldx #2
    jsr CHKIN
    ldx #0
@byte:
    stx at
    jsr CHRIN
    ldx at
    sta head,x
    inx
    cpx #5
    bne @byte
    lda head
    cmp #'B'
    bne @no
    lda head+1
    cmp #'W'
    bne @no
    lda head+2
    cmp #SAVE_VERSION
    bne @no
    lda head+3
    cmp #FLOORS
    bcs @no
    lda head+4
    cmp #4
    bcs @no
    clc
    rts
@no:
    sec
    rts

; The game in slot slot_ is taken up. Carry set if it could not be.
load_game:
    jsr disk_begin
    bcs @failed
    jsr open_save
    php
    jsr close_file
    jsr disk_end
    plp
    bcs @failed
    lda head+4
    sta skill
    lda head+3
    jsr load_floor      ; as the floor starts; the interrupts run again after
    lda #$0b
    sta $d011
    jsr disk_begin
    bcs @failed
    jsr open_save
    bcs @gone
    jsr get_state
    jsr close_file
    jsr disk_end
    ; what follows from the state
    lda #$ff
    sta near_x
    sta cur_set
    lda #0
    sta kept
    sta leaving
    sta dying
    lda #1
    sta playing
    clc
    rts
@gone:
    jsr close_file
    jsr disk_end
@failed:
    sec
    rts

; What each slot holds, into slot_floor ($ff: nothing) and slot_skill. Carry set if there is no drive.
look_slots:
    jsr disk_begin
    bcs @failed
    lda #0
    sta slot_
@slot:
    ldx slot_
    lda #$ff
    sta slot_floor,x
    jsr open_save
    bcs @empty
    ldx slot_
    lda head+3
    sta slot_floor,x
    lda head+4
    sta slot_skill,x
@empty:
    jsr close_file
    inc slot_
    lda slot_
    cmp #SLOTS
    bne @slot
    jsr disk_end
    clc
@failed:
    rts

; ---- the high scores ------------------------------------------------------------

load_scores:
    jsr disk_begin
    bcs @done
    lda #'R'
    jsr scores_name
    jsr open_file
    bne @close
    ldx #2
    jsr CHKIN
    jsr CHRIN
    cmp #'B'
    bne @close
    jsr CHRIN
    cmp #'W'
    bne @close
    lda #0
    sta at
@byte:
    jsr CHRIN
    ldx at
    sta table,x
    inc at
    lda at
    cmp #SCORES * ENTRY
    bne @byte
@close:
    jsr close_file
    jsr disk_end
@done:
    rts

save_scores:
    jsr disk_begin
    bcs @done
    lda #'W'
    jsr scores_name
    jsr scratch
    lda #'W'
    jsr scores_name
    jsr open_file
    bne @close
    ldx #2
    jsr CHKOUT
    lda #'B'
    jsr CHROUT
    lda #'W'
    jsr CHROUT
    lda #0
    sta at
@byte:
    ldx at
    lda table,x
    jsr CHROUT
    inc at
    lda at
    cmp #SCORES * ENTRY
    bne @byte
@close:
    jsr close_file
    jsr disk_end
@done:
    rts

look:           .byte "I0"
save_letters:   .byte "SAVE0,S,"
scores_letters: .byte "SCORES,S,"


name:       .res 12
said:       .res 2
head:       .res 5
slot_:      .res 1
slot_floor: .res SLOTS
slot_skill: .res SLOTS
stretch:    .res 1
run_count:  .res 1
run_value:  .res 1
zp_keep:    .res $100 - KERNAL_ZP
