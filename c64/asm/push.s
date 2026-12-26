; The secret walls. Pushed, a wall slides two tiles at 70/128 of a tile a second. While it moves, the map holds
; PUSHING in the one or two cells it covers, and the caster finds the face inside the cell.

PUSHING = 64
PSPEED  = 717           ; 256ths of a tile for each 50th of a second, times 256

.segment "BSS"
push_on:   .res 1
push_dir:  .res 1       ; 0 east, 1 west, 2 south, 3 north
push_frac: .res 1
push_pos:  .res 2       ; how far it has gone, 256 to the tile
push_kind: .res 1       ; the wall's value in the map
push_home: .res 2       ; the map address it started from
push_one:  .res 2       ; the first cell it covers now
push_lo:   .res 2       ; the solid part of the two cells, along the way it moves
push_top:  .res 2
push_shift: .res 1
pushed:    .res SECRETS
push_num:  .res 1
pushed_dir:  .res SECRETS   ; to put the wall back when the floor starts again
pushed_kind: .res SECRETS

.code
; the map steps east, west, south, north
stride_lo: .byte 1, <-1, 64, <-64
stride_hi: .byte 0, >-1, 0, >-64

push_reset:
    ldx #SECRETS - 1
    lda #0
@all:
    sta pushed,x
    dex
    bpl @all
    sta push_on
    rts

; Every pushed wall goes back where it was.
push_undo:
    ldx #SECRETS - 1
    stx push_num
@wall:
    ldx push_num
    lda pushed,x
    beq @next
    lda secret_z,x
    sta tmp
    lda secret_x,x
    ldy tmp
    jsr solid           ; only for mp: the tile's address
    ldx push_num
    lda pushed_dir,x
    sta push_dir
    ldy #0
    lda pushed_kind,x
    sta (mp),y
    jsr push_step
    ldy #0
    tya
    sta (mp),y
    jsr push_step
    ldy #0
    tya
    sta (mp),y
@next:
    dec push_num
    bpl @wall
    rts

; mp is at a wall the player pressed against, nx and nz hold the place. Pushes it if it is a secret one.
push_try:
    lda push_on
    bne @no
    ldx #SECRETS - 1
@find:
    lda secret_x,x
    cmp nx+1
    bne @next
    lda secret_z,x
    cmp nz+1
    beq @found
@next:
    dex
    bpl @find
@no:
    rts
@found:
    lda pushed,x
    bne @no
    stx push_num
    ; the way the player mostly looks
    ldy #0
    lda cx
    cmp cz
    bcs @alongx
    ldy #2
    lda negz
    jmp @way
@alongx:
    lda negx
@way:
    beq @plus
    iny
@plus:
    sty push_dir
    ; two free cells beyond it
    lda mp
    sta push_home
    lda mp+1
    sta push_home+1
    ldx #2
@free:
    jsr push_step
    ldy #0
    lda (mp),y
    bne @blocked
    jsr push_occupied
    bcs @blocked
    dex
    bne @free
    ldx push_num
    lda #1
    sta pushed,x
    sta push_on
    lda push_dir
    sta pushed_dir,x
    lda push_home
    sta mp
    lda push_home+1
    sta mp+1
    lda (mp),y
    sta push_kind
    sta pushed_kind,x
    lda #0
    sta push_frac
    sta push_pos
    sta push_pos+1
    jmp push_place
@blocked:
    rts

; mp one cell further the way the wall goes.
push_step:
    ldy push_dir
    clc
    lda mp
    adc stride_lo,y
    sta mp
    lda mp+1
    adc stride_hi,y
    sta mp+1
    rts

pushing:
    lda push_on
    bne @on
    rts
@on:
    ldx ticks
    beq push_place
@tick:
    clc
    lda push_frac
    adc #<PSPEED
    sta push_frac
    lda push_pos
    adc #>PSPEED
    sta push_pos
    bcc @no
    inc push_pos+1
@no:
    dex
    bne @tick
    lda push_pos+1
    cmp #2
    bcc push_place
    ; at the end: an ordinary wall two cells on
    lda #0
    sta push_on
    sta push_pos
    jsr push_home_mp
    ldy #0
    tya
    sta (mp),y
    jsr push_step
    ldy #0
    tya
    sta (mp),y
    jsr push_step
    ldy #0
    lda push_kind
    sta (mp),y
@done:
    rts

push_home_mp:
    lda push_home
    sta mp
    lda push_home+1
    sta mp+1
    rts

; Writes the cells the wall covers now, and the solid part of each.
push_place:
    jsr push_home_mp
    ldx push_pos+1
    beq @here
    ldy #0
    tya
    sta (mp),y          ; the first cell is left behind
    jsr push_step
@here:
    lda mp
    sta push_one
    lda mp+1
    sta push_one+1
    ldy #0
    lda #PUSHING
    sta (mp),y
    lda push_pos
    beq @whole
    jsr push_step
    ldy #0
    lda #PUSHING
    sta (mp),y
@whole:
    lda push_dir
    and #1
    bne @minus
    ; east or south: the first cell from the offset up, the next from nothing to the offset
    lda push_pos
    sta push_lo
    sta push_shift
    lda #255
    sta push_top
    lda #0
    sta push_lo+1
    lda push_pos
    sec
    sbc #1
    sta push_top+1
    rts
@minus:
    lda #0
    sta push_lo
    sec
    sbc push_pos
    sta push_lo+1       ; 256 - offset
    sta push_shift
    sec
    sbc #1
    sta push_top        ; 255 - offset
    lda #255
    sta push_top+1
    rts

; ---- casting ----------------------------------------------------------------

; A ray has come into a covered cell across a boundary of x (push_x) or z (push_z).
push_x:
    jsr push_part
    lda push_dir
    cmp #2
    bcs side_entry_x
    ; across the way it moves: the face lies a part of the cell further on
    lda negx
    bne @neg
    lda ahit
    jmp @near
@neg:
    lda atop
    eor #$ff
@near:
    cmp #0
    beq @flat
    jsr further_x
    jsr before_z
    jcs walk_on
@flat:
    jmp front_x
push_z:
    jsr push_part
    lda push_dir
    cmp #2
    bcc side_entry_z
    lda negz
    bne @neg
    lda ahit
    jmp @near
@neg:
    lda atop
    eor #$ff
@near:
    cmp #0
    beq @flat
    jsr further_z
    jsr before_x
    jcs walk_on
@flat:
    jmp front_z

walk_on:
    ldy #0
    sty door
    jmp walk

; The wall moves along z, the ray came in across x: either it meets the side, or the face further on.
side_entry_x:
    lda cz
    sta m
    jsr dist_along
    lda negz
    bne @neg
    lda pz
    clc
    adc res
    jmp @have
@neg:
    lda pz
    sec
    sbc res
@have:
    cmp ahit
    bcc @low
    cmp atop
    beq @side
    bcs @high
@side:
    lda push_shift
    sta shift
    ldx push_kind
    lda wall_ew,x
    sta u
    jsr face_x_call
    jmp shifted
@low:
    ; below the solid part: met only going up
    ldy negz
    jne walk_on
    sta tmp
    lda ahit
    sec
    sbc tmp
    jmp @gap
@high:
    ldy negz
    jeq walk_on
    sec
    sbc atop
@gap:
    jsr further_z
    jsr before_x
    jcs walk_on
    jmp front_z

side_entry_z:
    lda cx
    sta m
    jsr dist_along
    lda negx
    bne @neg
    lda px
    clc
    adc res
    jmp @have
@neg:
    lda px
    sec
    sbc res
@have:
    cmp ahit
    bcc @low
    cmp atop
    beq @side
    bcs @high
@side:
    lda push_shift
    sta shift
    ldx push_kind
    lda wall_ns,x
    sta u
    jsr face_z_call
    jmp shifted
@low:
    ldy negx
    jne walk_on
    sta tmp
    lda ahit
    sec
    sbc tmp
    jmp @gap
@high:
    ldy negx
    jeq walk_on
    sec
    sbc atop
@gap:
    jsr further_x
    jsr before_z
    jcs walk_on
    jmp front_x

; wallhit ends the ray with its own return, so the faces are reached as subroutines.
face_x_call:
    jmp face_x
face_z_call:
    jmp face_z
shifted:
    lda #0
    sta shift
    rts

front_x:
    ldx push_kind
    lda wall_ew,x
    sta u
    jmp face_x
front_z:
    ldx push_kind
    lda wall_ns,x
    sta u
    jmp face_z

; ahit and atop for the cell at mp.
push_part:
    ldx #0
    lda mp
    cmp push_one
    bne @two
    lda mp+1
    cmp push_one+1
    beq @got
@two:
    inx
@got:
    lda push_lo,x
    sta ahit
    lda push_top,x
    sta atop
    rts

; res = dist * m / 256
dist_along:
    lda dist
    sta val
    lda dist+1
    sta val+1
    jmp mul16

; dist = dist + A/256 of a cell along x or z
further_x:
    sta m
    lda dx
    sta val
    lda dx+1
    sta val+1
    jmp further
further_z:
    sta m
    lda dz
    sta val
    lda dz+1
    sta val+1
further:
    jsr mul16
    clc
    lda dist
    adc res
    sta dist
    lda dist+1
    adc res+1
    sta dist+1
    rts

; Carry set if dist is not before the next boundary of x or z.
before_x:
    lda dist+1
    cmp sidex+1
    bne @done
    lda dist
    cmp sidex
@done:
    rts
before_z:
    lda dist+1
    cmp sidez+1
    bne @done
    lda dist
    cmp sidez
@done:
    rts
