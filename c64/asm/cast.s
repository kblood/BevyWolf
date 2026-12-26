; The caster: one ray, one column of the picture.

; From ray (0..1023): signs, table indices, |cos| and |sin|.
direction:
    lda #0
    sta rx256
    sta rz256
    sta negx
    sta negz
    lda ray+1
    and #3
    beq @signs
    cmp #1
    bne @two
    inc negx
    bne @signs
@two:
    cmp #2
    bne @three
    inc negx
    inc negz
    bne @signs
@three:
    inc negz
@signs:
    lda ray+1
    and #1
    bne @odd
    lda ray
    sta rx
    eor #$ff
    clc
    adc #1
    sta rz
    bne @look
    inc rz256
    bne @look
@odd:
    lda ray
    sta rz
    eor #$ff
    clc
    adc #1
    sta rx
    bne @look
    inc rx256
@look:
    lda rx256
    bne @cx0
    ldy rx
    lda cosine,y
    bne @cx
@cx0:
    lda #0
@cx:
    sta cx
    lda rz256
    bne @cz0
    ldy rz
    lda cosine,y
    bne @cz
@cz0:
    lda #0
@cz:
    sta cz
    rts

; Casts the ray of column colx and fills colp and colt.
cast:
    ldx colx
    lda angle
    clc
    adc col_lo,x
    sta ray
    lda angle+1
    adc col_hi,x
    and #3
    sta ray+1
    ldx reuon
    beq @soft
    ; the ray's numbers from the REU: eight bytes at eight times its angle
    sta tmp
    lda ray
    asl
    rol tmp
    asl
    rol tmp
    asl
    rol tmp
    sta REU_AT
    lda tmp
    sta REU_AT+1
    lda #FETCH_AGAIN
    sta REU_CMD
    jmp @sides
@soft:
    jsr direction

    lda rx256
    bne @dx0
    ldy rx
    lda delta_lo,y
    sta dx
    lda delta_hi,y
    sta dx+1
    jmp @dz
@dx0:
    lda delta_lo+256
    sta dx
    lda delta_hi+256
    sta dx+1
@dz:
    lda rz256
    bne @dz0
    ldy rz
    lda delta_lo,y
    sta dz
    lda delta_hi,y
    sta dz+1
    jmp @sides
@dz0:
    lda delta_lo+256
    sta dz
    lda delta_hi+256
    sta dz+1

@sides:
    ; distance to the first boundary each way, and the steps through the map
    ldx #1
    ldy #0
    lda px
    cpy negx
    bne @left
    eor #$ff
    jmp @mx
@left:
    ldx #$ff
    ldy #$ff
@mx:
    stx sx
    sty sx+1
    sta m
    ; the run over open floor steps along x in Y: iny or dey, and the other to take a step back
    lda #$c8
    cpx #1
    beq :+
    lda #$88
:   sta run_x
    lda m
    jsr side_x_mul
    lda res
    sta sidex
    lda res+1
    sta sidex+1

    ldx #64
    ldy #0
    lda pz
    cpy negz
    bne @up
    eor #$ff
    jmp @mz
@up:
    ldx #<-64
    ldy #$ff
@mz:
    stx sz
    sty sz+1
    stx run_z+1
    sty run_zh+1
    jsr side_z_mul
    lda res
    sta sidez
    lda res+1
    sta sidez+1

    ; mp = map + z * 64 + x
    lda #0
    sta mp
    lda pz+1
    lsr
    ror mp
    lsr
    ror mp
    sta mp+1
    lda mp
    clc
    adc px+1
    sta mp
    lda mp+1
    adc #>map
    sta mp+1

    ldy #0
    sty door
    lda (mp),y
    jpl run             ; not in a door: nothing to remember of the cell left
    and #$7f
    tax
    lda door_vert,x
    beq @across
    lda #1
    sta door
    bne walk
@across:
    lda #2
    sta door

walk:
    lda sidex+1
    cmp sidez+1
    bcc stepx
    bne stepz
    lda sidex
    cmp sidez
    bcs stepz
stepx:
    lda sidex
    sta dist
    clc
    adc dx
    sta sidex
    lda sidex+1
    sta dist+1
    adc dx+1
    sta sidex+1
    clc
    lda mp
    adc sx
    sta mp
    lda mp+1
    adc sx+1
    sta mp+1
    lda (mp),y
cell_x:
    beq empty
    bmi todoor
    ; a wall, met going east or west
    cmp #PUSHING
    bcc @wall
    bne empty           ; a blocking thing: the ray passes
    jmp push_x
@wall:
    tax
    lda door
    cmp #2
    beq @jamb
    lda wall_ew,x
    jmp @tex
@jamb:
    lda #JAMB_EW
@tex:
    sta u
face_x:
    lda #$80
    sta face
    lda cz
    sta m
    lda negz
    sta tmp
    lda pz
    ldx negx
    jmp wallhit
empty:
empty2:
    sty door            ; 0
    jmp run
todoor:
    jmp doorcell
stepz:
    lda sidez
    sta dist
    clc
    adc dz
    sta sidez
    lda sidez+1
    sta dist+1
    adc dz+1
    sta sidez+1
    clc
    lda mp
    adc sz
    sta mp
    lda mp+1
    adc sz+1
    sta mp+1
    lda (mp),y
cell_z:
    beq empty2
    bmi todoor
    cmp #PUSHING
    bcc @wall
    bne empty2
    jmp push_z
@wall:
    tax
    lda door
    cmp #1
    beq @jamb
    lda wall_ns,x
    jmp @tex
@jamb:
    lda #JAMB_NS
@tex:
    sta u
face_z:
    lda #0
    sta face
    lda cx
    sta m
    lda negx
    sta tmp
    lda negz
    eor #1
    tax
    lda px

; A: position along the face, tmp: the ray runs down it, m: its cosine, X: mirror the texture, u: texture.
wallhit:
    sta tmp+1
    stx tmp+2
    jsr dist_mul
    lda tmp
    bne @down
    lda tmp+1
    clc
    adc res
    jmp @at
@down:
    lda tmp+1
    sec
    sbc res
@at:
    sec
    sbc shift
    lsr
    lsr
    lsr
    lsr
    ldx tmp+2
    beq @straight
    eor #15
@straight:
    ora u

; A: texture and column, dist: distance along the ray.
finish:
    ldx colx
    sta colt,x
    lda col_cos,x
    sta m
    lda mp
    sta keylo,x
    lda mp+1
    eor face
    sta keyhi,x
    jsr dist_mul
    ; 16ths of a tile for the things in front
    lda res+1
    cmp #16
    bcs @far
    asl
    asl
    asl
    asl
    sta tmp
    lda res
    lsr
    lsr
    lsr
    lsr
    ora tmp
    bne @depth
@far:
    lda #255
@depth:
    sta zbuf,x
    ; 32nds of a tile
    lda res+1
    cmp #$10            ; sixteen tiles
    bcc @near
    lda #$ff
    sta res
    lda #$0f
@near:
    lsr
    ror res
    lsr
    ror res
    lsr
    ror res
    clc
    adc #>height_tab
    sta res+1
    lda res
    sta val
    lda res+1
    sta val+1
    ldy #0
    lda (val),y
    ldx colx
    sta colp,x
    rts

; A door stands in the middle of its cell and slides aside.
doorcell:
    and #$7f
    tax
    lda door_vert,x
    bne @vertical
    ; its plane lies across z
    lda #2
    sta door
    lda dz+1
    lsr
    sta tmp+1
    lda dz
    ror
    sta tmp
    sec
    lda sidez
    sbc tmp
    sta tmp
    lda sidez+1
    sbc tmp+1
    sta tmp+1
    ; before the ray leaves the cell through a side, and not behind the face it came in by
    lda tmp+1
    cmp sidex+1
    bcc @hz1
    bne @missed
    lda tmp
    cmp sidex
    bcs @missed
@hz1:
    jsr behind
    bcc @missed
    lda cx
    sta m
    jsr along
    lda negx
    bne @hzneg
    lda px
    clc
    adc res
    jmp @hzat
@hzneg:
    lda px
    sec
    sbc res
@hzat:
    ldy negz
    jmp @slid
@missed:
    ldy #0
    jmp walk
@vertical:
    lda #1
    sta door
    lda dx+1
    lsr
    sta tmp+1
    lda dx
    ror
    sta tmp
    sec
    lda sidex
    sbc tmp
    sta tmp
    lda sidex+1
    sbc tmp+1
    sta tmp+1
    lda tmp+1
    cmp sidez+1
    bcc @vx1
    bne @missed
    lda tmp
    cmp sidez
    bcs @missed
@vx1:
    jsr behind
    bcc @missed
    lda cz
    sta m
    jsr along
    lda negz
    bne @vneg
    lda pz
    clc
    adc res
    jmp @vat
@vneg:
    lda pz
    sec
    sbc res
@vat:
    pha
    lda negx
    eor #1
    tay
    pla
@slid:
    ; A: place along the door, Y: mirror it
    sec
    sbc dooropen,x
    bcc @missed
    lsr
    lsr
    lsr
    lsr
    cpy #0
    beq @straight
    eor #15
@straight:
    ora door_tex,x
    pha
    lda #$40
    sta face
    lda tmp
    sta dist
    lda tmp+1
    sta dist+1
    pla
    jmp finish

; Carry set if the plane at tmp is not behind the face at dist.
behind:
    lda tmp+1
    cmp dist+1
    bne @done
    lda tmp
    cmp dist
@done:
    rts

; res = tmp * m / 256, keeping tmp, tmp+1 and X.
along:
    lda tmp
    sta val
    lda tmp+1
    sta val+1
    jmp mul16

; Over open floor, the usual case, in a tighter loop than the one above. mp is the start of the cell's row
; meanwhile and Y its column. Anything in a cell goes back to the loop above, which takes the step again.
run:
    lda mp
    and #63
    tay
    eor mp
    sta mp
run_next:
    lda sidex+1
    cmp sidez+1
    bcc run_x
    bne run_down
    lda sidex
    cmp sidez
    bcs run_down
run_x:                  ; carry is clear
    iny                 ; or dey
    lda (mp),y
    bne hit_x
    lda sidex
    adc dx
    sta sidex
    lda sidex+1
    adc dx+1
    sta sidex+1
    cmp sidez+1
    bcc run_x
    bne run_down
    lda sidex
    cmp sidez
    bcc run_x
run_down:
    lda mp
    clc
run_z:
    adc #64             ; or -64
    sta mp
    lda mp+1
run_zh:
    adc #0              ; or -1
    sta mp+1
    lda (mp),y
    bne hit_z
    clc
    lda sidez
    adc dz
    sta sidez
    lda sidez+1
    adc dz+1
    sta sidez+1
    jmp run_next
; Something in the cell just stepped into: take note of it as the loop above would have, and go on there.
.macro take_step side, delta
    lda side
    sta dist
    clc
    adc delta
    sta side
    lda side+1
    sta dist+1
    adc delta+1
    sta side+1
.endmacro
hit_x:
    tya
    ora mp
    sta mp
    ldy #0
    take_step sidex, dx
    lda (mp),y
    jmp cell_x
hit_z:
    tya
    ora mp
    sta mp
    ldy #0
    take_step sidez, dz
    lda (mp),y
    jmp cell_z
