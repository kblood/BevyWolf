; What stands and lies on the floor: which of it is in view, drawing it over the walls, and picking it up.
;
; The things lie at tile centres. A floor's things stay in the cartridge, row by row; those within NEARBY tiles of the
; player are copied from there whenever the player comes into another tile, and only those are looked at, once a
; picture. What has been taken is remembered in a bit for each, what has been dropped in a list of its own. The ones in view are drawn far to near into the screen
; memory the walls were just painted in, column by column, where the thing is nearer than the column's wall.

NEARBY  = 11
MAXVIS  = 16
NOTHING = $ff           ; a thing that has been taken
FIXTURE = 65            ; in the map: a blocking thing stands here
CLEARED = 32            ; the texel that leaves the screen as it is
MIDDLE  = TEXELS / 2
USTEP   = 4915 * TEXELS / 32    ; texels for a column, 256 to the texel, for each 16th of a tile of distance
VSTEP   = 2949 * TEXELS / 32    ; and for a half row

.zeropage
vu:     .res 20         ; the texel each half of the rows shows, upper and lower
vl:     .res 20
src:    .res 2
pic:    .res 2
ttx:    .res 1          ; the player's tile
ttz:    .res 1
tdx:    .res 1
tdz:    .res 1
depth:  .res 2
side:   .res 2
ustep:  .res 2
vstep:  .res 2
upos:   .res 2
vpos:   .res 2
zoom:   .res 2
left:   .res 2
colbuf: .res CLEARED + 1        ; the colours of the texture column, and the one that draws nothing

; The things near the player. ln_idh has bit 7 set for one that was dropped, and ln_idl is then its place in that list.
; Under the chips: read with $01 = $34, written with $33 or $34.
.segment "NEARLIST"
ln_x:       .res 256
ln_z:       .res 256
ln_pic:     .res 256
ln_give:    .res 256
ln_idl:     .res 256
ln_idh:     .res 256

.segment "BSS"
taken:      .res 64     ; of the floor's things, up to 512
drop_x:     .res MAXDROPS
drop_z:     .res MAXDROPS
drop_pic:   .res MAXDROPS       ; NOTHING once taken
drop_give:  .res MAXDROPS
drops:      .res 1
changed:    .res 1      ; counts what is taken and dropped
thing_at:   .res 2      ; the thing being listed
thing_end:  .res 2
near_x:     .res 1      ; the tile the list was made for
near_z:     .res 1
nears:      .res 1
cosk_lo:    .res NEARBY + 1     ; k * |cos| and k * |sin| of the way the player looks
cosk_hi:    .res NEARBY + 1
sink_lo:    .res NEARBY + 1
sink_hi:    .res NEARBY + 1
offd:       .res 2      ; what the player's place within the tile adds to depth and to the way aside
offs:       .res 2
visible:    .res 1
vis_d:      .res MAXVIS ; far to near
vis_lo:     .res MAXVIS
vis_hi:     .res MAXVIS
vis_pic:    .res MAXVIS
vis_at:     .res 1
pic_x:      .res 1
pic_y:      .res 1
pic_w:      .res 1
pic_h:      .res 1
stride:     .res 1
unpacked:   .res 1      ; the texture column in the tables
column_at:  .res 1
dist16:     .res 1      ; how far off the thing being drawn is, 16 to the tile
first_row:  .res 1
last_row:   .res 1
aimed:      .res 1      ; the screen the column code writes to, 0 or 4
next_life:  .res 1      ; the score's top two digits at which there is another life

.segment "CACHE"
keptfor:    .res 10
kept:       .res 1
kept_d:     .res MAXVIS
kept_lo:    .res MAXVIS
kept_hi:    .res MAXVIS
kept_pic:   .res MAXVIS
.segment "BSS"

.segment "TABLES"
keep_hi:    .byte $0f,$0f,$0f,$0f,$ff,$0f,$0f,$0f,$0f,$0f,$0f,$0f,$0f,$0f,$0f,$0f
keep_lo:    .byte $f0,$f0,$f0,$f0,$ff,$f0,$f0,$f0,$f0,$f0,$f0,$f0,$f0,$f0,$f0,$f0
put_hi:     .byte $00,$10,$20,$30,$00,$50,$60,$70,$80,$90,$a0,$b0,$c0,$d0,$e0,$f0
put_lo:     .byte $00,$01,$02,$03,$00,$05,$06,$07,$08,$09,$0a,$0b,$0c,$0d,$0e,$0f

bit_of:     .byte 1, 2, 4, 8, 16, 32, 64, 128

.code
; The list of the things near the player's tile.
list_near:
    lda px+1
    sta near_x
    lda pz+1
    sta near_z
    ; the first thing of the first row to look at, and the first after the last
    sec
    sbc #NEARBY
    bcs :+
    lda #0
:   tax
    lda row_lo,x
    sta thing_at
    lda row_hi,x
    sta thing_at+1
    lda near_z
    clc
    adc #NEARBY + 1
    cmp #65
    bcc :+
    lda #64
:   tax
    lda row_lo,x
    sta thing_end
    lda row_hi,x
    sta thing_end+1
    ; four bytes each: x, z, picture, what it gives
    lda thing_at
    asl
    sta src
    lda thing_at+1
    rol
    sta src+1
    asl src
    rol src+1
    clc
    lda src
    adc things_at
    sta src
    lda src+1
    adc things_at+1
    sta src+1
    lda things_bank
    sta rombank
    sta BANKREG
    lda #$33            ; the cartridge at $8000; what is written under the chips goes to the RAM there
    sta $01
    ldx #0
@thing:
    lda thing_at
    cmp thing_end
    lda thing_at+1
    sbc thing_end+1
    bcs @listed
    cpx #MAXNEAR
    bcs @listed
    ldy #0
    lda (src),y
    sec
    sbc near_x
    clc
    adc #NEARBY
    cmp #2 * NEARBY + 1
    bcs @next
    lda thing_at
    and #7
    tay
    lda bit_of,y
    sta tmp
    lda thing_at+1
    lsr
    lda thing_at
    ror
    lsr
    lsr
    tay
    lda taken,y
    and tmp
    bne @next
    ldy #0
    lda (src),y
    sta ln_x,x
    iny
    lda (src),y
    sta ln_z,x
    iny
    lda (src),y
    sta ln_pic,x
    iny
    lda (src),y
    sta ln_give,x
    lda thing_at
    sta ln_idl,x
    lda thing_at+1
    sta ln_idh,x
    inx
@next:
    inc thing_at
    bne :+
    inc thing_at+1
:   clc
    lda src
    adc #4
    sta src
    bcc @thing
    inc src+1
    bne @thing
@listed:
    lda #$34            ; RAM everywhere
    sta $01
    ; and what has been dropped
    ldy #0
@drop:
    cpy drops
    beq @done
    cpx #MAXNEAR
    bcs @done
    lda drop_pic,y
    cmp #NOTHING
    beq @nextdrop
    lda drop_x,y
    sec
    sbc near_x
    clc
    adc #NEARBY
    cmp #2 * NEARBY + 1
    bcs @nextdrop
    lda drop_z,y
    sec
    sbc near_z
    clc
    adc #NEARBY
    cmp #2 * NEARBY + 1
    bcs @nextdrop
    lda drop_x,y
    sta ln_x,x
    lda drop_z,y
    sta ln_z,x
    lda drop_pic,y
    sta ln_pic,x
    lda drop_give,y
    sta ln_give,x
    tya
    sta ln_idl,x
    lda #$80
    sta ln_idh,x
    inx
@nextdrop:
    iny
    bne @drop
@done:
    stx nears
    lda #$35
    sta $01
    rts

; Something falls where actor X is: A what it gives, Y its picture. Keeps X.
drop_thing:
    sta tmp
    sty tmp+1
    ldy drops
    cpy #MAXDROPS
    bcs @full
    lda actor_xh,x
    sta drop_x,y
    lda actor_zh,x
    sta drop_z,y
    lda tmp
    sta drop_give,y
    lda tmp+1
    sta drop_pic,y
    inc drops
    inc changed
    lda #$ff
    sta near_x          ; list it
@full:
    rts

; Once a picture: the tables for the way the player looks.
view_tables:
    jsr looking
    lda #0
    sta cosk_lo
    sta cosk_hi
    sta sink_lo
    sta sink_hi
    ldx #1
@k:
    clc
    lda cosk_lo-1,x
    adc cx
    sta cosk_lo,x
    lda cosk_hi-1,x
    adc #0
    sta cosk_hi,x
    clc
    lda sink_lo-1,x
    adc cz
    sta sink_lo,x
    lda sink_hi-1,x
    adc #0
    sta sink_hi,x
    inx
    cpx #NEARBY + 1
    bne @k
    ; how far the middle of the player's tile is from the player, along x and z
    lda #128
    sec
    sbc px
    sta tmp             ; signed: -127..128, the sign in the carry
    lda #0
    rol
    eor #1
    sta tmp+1           ; 1: negative
    lda #128
    sec
    sbc pz
    sta tmp+2
    lda #0
    rol
    eor #1
    sta tmp+3
    ; depth = dx * cos + dz * sin
    lda #0
    sta offd
    sta offd+1
    sta offs
    sta offs+1
    lda tmp
    ldx tmp+1
    ldy cx
    jsr part            ; res = |dx| * |cos|, A = its sign
    eor negx
    ldx #0
    jsr off_add
    lda tmp+2
    ldx tmp+3
    ldy cz
    jsr part
    eor negz
    ldx #0
    jsr off_add
    ; aside = dz * cos - dx * sin
    lda tmp+2
    ldx tmp+3
    ldy cx
    jsr part
    eor negx
    ldx #2
    jsr off_add
    lda tmp
    ldx tmp+1
    ldy cz
    jsr part
    eor negz
    eor #1
    ldx #2
    jmp off_add

; A: a signed byte, X: 1 if negative, Y: a factor. res = |A| * Y / 256, returns X.
part:
    cpx #0
    beq @positive
    eor #$ff
    clc
    adc #1
@positive:
    sty m
    sta val
    lda #0
    sta val+1
    txa
    pha
    lda tmp
    pha
    jsr mul16
    pla
    sta tmp
    pla
    rts

; Adds res to offd+X, or takes it away if A is 1.
off_add:
    cmp #0
    bne @minus
    clc
    lda offd,x
    adc res
    sta offd,x
    lda offd+1,x
    adc res+1
    sta offd+1,x
    rts
@minus:
    sec
    lda offd,x
    sbc res
    sta offd,x
    lda offd+1,x
    sbc res+1
    sta offd+1,x
    rts

; depth or side (X = 0 or 2 from depth) takes the table's entry Y, negated if A is 1.
.macro take_entry to, lo, hi
    .local minus, done
    bne minus
    clc
    lda to
    adc lo,y
    sta to
    lda to+1
    adc hi,y
    sta to+1
    jmp done
minus:
    sec
    lda to
    sbc lo,y
    sta to
    lda to+1
    sbc hi,y
    sta to+1
done:
.endmacro

; Carry set if the things in view are those of the last picture: the same place and view, the same health,
; ammunition and weapon (which decide what can be picked up), and no list to be made again. Takes note if not.
same_things:
    ldy #0
    ldx #5
@place:
    lda px,x
    cmp keptfor,x
    beq :+
    sta keptfor,x
    iny
:   dex
    bpl @place
.macro same what, at
    lda what
    cmp keptfor + at
    beq :+
    sta keptfor + at
    iny
:
.endmacro
    same health, 6
    same ammo, 7
    same weapon, 8
    same changed, 9
    lda near_x
    cmp #$ff
    beq @no
    cpy #1
    bcs @no
    sec
    rts
@no:
    clc
    rts

; Looks at everything near: takes what can be taken and lists what is in view.
find_visible:
    jsr same_things
    bcc @afresh
    ldx kept
    stx visible
    beq @none
@back:
    lda kept_d-1,x
    sta vis_d-1,x
    lda kept_lo-1,x
    sta vis_lo-1,x
    lda kept_hi-1,x
    sta vis_hi-1,x
    lda kept_pic-1,x
    sta vis_pic-1,x
    dex
    bne @back
@none:
    jsr looking
    jmp actors_in_view
@afresh:
    lda px+1
    cmp near_x
    bne @list
    lda pz+1
    cmp near_z
    beq @listed
@list:
    jsr list_near
@listed:
    jsr view_tables
    lda #0
    sta visible
    lda nears
    sta vis_at
    lda #$34            ; RAM everywhere: the list lies under the chips (the interrupt switches them in for itself)
    sta $01
each_thing:
    lda vis_at
    beq @all
    dec vis_at
    jmp @more
@all:
    lda #$35
    sta $01
    ldx visible
    stx kept
    beq @kept
@keep:
    lda vis_d-1,x
    sta kept_d-1,x
    lda vis_lo-1,x
    sta kept_lo-1,x
    lda vis_hi-1,x
    sta kept_hi-1,x
    lda vis_pic-1,x
    sta kept_pic-1,x
    dex
    bne @keep
@kept:
    jmp actors_in_view
@more:
    ldx vis_at
    lda ln_pic,x
    cmp #NOTHING
    beq each_thing
    lda ln_x,x
    sec
    sbc px+1
    sta tdx
    lda ln_z,x
    sec
    sbc pz+1
    sta tdz
    lda ln_give,x
    beq @look
    jsr touch
    bcs each_thing
@look:
    stx tmp             ; the thing
    lda offd
    sta depth
    lda offd+1
    sta depth+1
    lda offs
    sta side
    lda offs+1
    sta side+1
    ; depth += dx * cos + dz * sin first: what is behind, or too far, needs no way aside
    ldx #0
    lda tdx
    bpl @xp
    eor #$ff
    clc
    adc #1
    inx
@xp:
    tay
    sty tmp+1           ; |dx| and whether it is negative
    stx tmp+2
    txa
    eor negx
    take_entry depth, cosk_lo, cosk_hi
    ldx #0
    lda tdz
    bpl @zp
    eor #$ff
    clc
    adc #1
    inx
@zp:
    tay
    txa
    eor negz
    take_entry depth, sink_lo, sink_hi
    lda depth+1
    cmp #12             ; behind (the sign) or too far: in_view would say no
    jcs each_thing
    ; aside += dz * cos - dx * sin
    txa
    eor negx
    take_entry side, cosk_lo, cosk_hi
    ldy tmp+1
    lda tmp+2
    eor negz
    eor #1
    take_entry side, sink_lo, sink_hi
    jsr in_view
    jcc each_thing
    ldx tmp
    ldy ln_pic,x
    jsr list_visible
    jmp each_thing

; Is what lies depth ahead and side aside to be drawn: a quarter of a tile to twelve tiles off, and not further aside
; than it is far and half a tile? Carry set if so, and A then the depth in 16ths of a tile.
in_view:
    lda depth+1
    bmi @no
    bne @far_enough
    lda depth
    cmp #64
    bcc @no
@far_enough:
    lda depth+1
    cmp #12
    bcs @no
    ; not further aside than it is far, and half a tile
    lda side+1
    bpl @right
    sec
    lda #0
    sbc side
    tax
    lda #0
    sbc side+1
    jmp @aside
@right:
    ldx side
@aside:
    tay
    txa
    sec
    sbc #128
    tax
    tya
    sbc #0
    bmi @inside
    cmp depth+1
    bcc @inside
    bne @no
    cpx depth
    bcs @no
@inside:
    ; 16ths of a tile
    lda depth+1
    asl
    asl
    asl
    asl
    sta tmp+1
    lda depth
    lsr
    lsr
    lsr
    lsr
    ora tmp+1
    sec
    rts
@no:
    clc
    rts

; A: distance in 16ths, Y: picture, side: the way aside. Keeps the list far to near.
list_visible:
    sta tmp+1
    sty tmp+2
    ldx visible
    cpx #MAXVIS
    bcc @room
    ; full: the farthest goes, if the new one is nearer
    cmp vis_d
    bcs @done
    ldx #0
@drop:
    lda vis_d+1,x
    sta vis_d,x
    lda vis_lo+1,x
    sta vis_lo,x
    lda vis_hi+1,x
    sta vis_hi,x
    lda vis_pic+1,x
    sta vis_pic,x
    inx
    cpx #MAXVIS - 1
    bne @drop
    stx visible
@room:
    ldx visible
@shift:
    cpx #0
    beq @put
    lda vis_d-1,x
    cmp tmp+1
    bcs @put
    sta vis_d,x
    lda vis_lo-1,x
    sta vis_lo,x
    lda vis_hi-1,x
    sta vis_hi,x
    lda vis_pic-1,x
    sta vis_pic,x
    dex
    jmp @shift
@put:
    lda tmp+1
    sta vis_d,x
    lda side
    sta vis_lo,x
    lda side+1
    sta vis_hi,x
    lda tmp+2
    sta vis_pic,x
    inc visible
@done:
    rts

; Draws the listed things into the back screen.
draw_things:
    jsr aim_screen
    lda #0
    sta vis_at
@next:
    lda vis_at
    cmp visible
    bcs @done
    jsr draw_one
    inc vis_at
    jmp @next
@done:
    rts

draw_one:
    ldx vis_at
    lda vis_d,x
    sta dist16
    ldy vis_pic,x
    lda picture_lo,y
    sta pic
    lda picture_hi,y
    sta pic+1
    lda picture_bank,y
    rom_in              ; and the bank stays chosen for the columns
    ldy #0
    lda (pic),y
    sta pic_x
    iny
    lda (pic),y
    sta pic_y
    iny
    lda (pic),y
    sta pic_w
    iny
    lda (pic),y
    sta pic_h
    rom_out
    ldy dist16
    lda zoom_lo,y
    sta zoom
    sta val
    lda zoom_hi,y
    sta zoom+1
    sta val+1

    ; the column of its middle: 20 + aside * zoom, 256 to the column
    lda vis_lo,x
    sta tmp
    lda vis_hi,x
    sta tmp+1
    bpl @abs
    sec
    lda #0
    sbc tmp
    sta tmp
    lda #0
    sbc tmp+1
    sta tmp+1
@abs:
    ; aside in 64ths of a tile, or beyond four tiles in 16ths
    ldy #2
    lda tmp+1
    cmp #4
    bcc @fine
    ldy #4
@fine:
    sty tmp+2
@halve:
    lsr tmp+1
    ror tmp
    dey
    bne @halve
    lda tmp
    sta m
    jsr mul16
    ldy tmp+2
@double:
    asl res
    rol res+1
    dey
    bne @double
    ldx vis_at
    lda vis_hi,x
    bmi @leftward
    clc
    lda res
    sta left
    lda res+1
    adc #20
    sta left+1
    jmp @middle
@leftward:
    sec
    lda #0
    sbc res
    sta left
    lda #20
    sbc res+1
    sta left+1
@middle:
    ; the left edge: x texels right of the picture's left, which is half a tile left of the middle
    lda pic_x
    sec
    sbc #MIDDLE
    bpl @pos
    eor #$ff
    clc
    adc #1
@pos:
    tay
    lda texel_off,y
    sta m
    jsr mul16           ; val is still the zoom
    lda pic_x
    cmp #MIDDLE
    bcs @add
    sec
    lda left
    sbc res
    sta left
    lda left+1
    sbc res+1
    sta left+1
    jmp @edge
@add:
    clc
    lda left
    adc res
    sta left
    lda left+1
    adc res+1
    sta left+1
@edge:
    ; the first column whose middle it covers, and the one after the last
    lda left
    cmp #128            ; carry: the rounding
    lda left+1
    adc #0
    sta column_at
    ldy pic_w
    lda texel_off,y
    sta m
    jsr mul16
    clc
    lda left
    adc res
    tax
    lda left+1
    adc res+1
    cpx #128
    adc #0
    bmi @hidden         ; all of it is left of the screen
    cmp #41
    bcc @end
    lda #40
@end:
    sta tmp             ; the column after the last
    ; is any of those columns farther off than it is?
    ldx column_at
    bpl @seek
    ldx #0
@seek:
    cpx tmp
    bcs @hidden
    lda dist16
    cmp zbuf,x
    bcc @shows
    inx
    bne @seek
@hidden:
    rts
@shows:
    ; texels for each column and for each half row
    lda dist16
    sta m
    lda #<USTEP
    sta val
    lda #>USTEP
    sta val+1
    jsr mul16
    lda res
    sta ustep
    lda res+1
    sta ustep+1
    lda #<VSTEP
    sta val
    lda #>VSTEP
    sta val+1
    jsr mul16
    lda res
    sta vstep
    lda res+1
    sta vstep+1
    jsr rows
    bcc @hidden
    lda pic_h
    clc
    adc #1
    lsr
    sta stride
    jsr unpack_setup
    ; the texel in the middle of the first column
    lda #128
    sec
    sbc left
    sta m
    lda ustep
    sta val
    lda ustep+1
    sta val+1
    jsr mul16
    lda res
    sta upos
    lda res+1
    sta upos+1
    lda #$ff
    sta unpacked
    lda reuon
    beq @unready
    ldx vis_at
    lda vis_pic,x
    jsr reu_picture
@unready:
    jsr set_rows
    jsr patch_end
    ldx #<oldp          ; where a column drawn over is noted: it must be painted afresh the next time this
    lda back            ; screen's turn comes
    beq col_first
    ldx #<(oldp + 40)
col_first:
    stx mark+1
col_next:
    lda upos+1
    cmp pic_w
    bcs col_done
    ldx column_at
    bmi col_step
    cpx #40
    bcs col_done
    lda dist16
    cmp zbuf,x
    bcs col_step
    lda upos+1
    cmp unpacked
    beq col_have
    sta unpacked
    jsr unpack
col_have:
    ldx column_at
call_column:
    jsr $ffff
    ldx column_at
    lda #$ff
mark:
    sta oldp,x
col_step:
    inc column_at
    clc
    lda upos
    adc ustep
    sta upos
    lda upos+1
    adc ustep+1
    sta upos+1
    bcc col_next
col_done:
    jsr unpatch_end
col_nothing:
    rts

; vu and vl for the picture, from the middle of the screen down and then up, a character row (two half rows) at a
; time. Carry set if any row shows it, with first_row and last_row then holding the rows that do.
rows:
    ldx #19
    lda #CLEARED
@clear:
    sta vu,x
    sta vl,x
    dex
    bpl @clear
    lda #$ff
    sta first_row
    lda #0
    sta last_row
    ; half a row below the middle: the middle texel - y + vstep / 2
    lda vstep+1
    lsr
    sta tmp+1
    lda vstep
    ror
    sta tmp
    sta vpos
    lda #MIDDLE
    sec
    sbc pic_y
    sta tmp+2
    clc
    adc tmp+1
    sta vpos+1
    ldx #10
@down:
    lda vpos+1
    bmi @above
    cmp pic_h
    bcs @up
    sta vu,x
    stx last_row
    cpx first_row
    bcs @above
    stx first_row
@above:
    clc
    lda vpos
    adc vstep
    sta vpos
    lda vpos+1
    adc vstep+1
    sta vpos+1
    bmi @above2
    cmp pic_h
    bcs @up
    sta vl,x
    stx last_row
    cpx first_row
    bcs @above2
    stx first_row
@above2:
    clc
    lda vpos
    adc vstep
    sta vpos
    lda vpos+1
    adc vstep+1
    sta vpos+1
    inx
    cpx #20
    bne @down
@up:
    sec
    lda #0
    sbc tmp
    sta vpos
    lda tmp+2
    sbc tmp+1
    sta vpos+1
    ldx #9
@upward:
    lda vpos+1
    bmi @out
    cmp pic_h
    bcs @below
    sta vl,x
    stx first_row
    cpx last_row
    bcc @below
    stx last_row
@below:
    sec
    lda vpos
    sbc vstep
    sta vpos
    lda vpos+1
    sbc vstep+1
    sta vpos+1
    bmi @out
    cmp pic_h
    bcs @below2
    sta vu,x
    stx first_row
    cpx last_row
    bcc @below2
    stx last_row
@below2:
    sec
    lda vpos
    sbc vstep
    sta vpos
    lda vpos+1
    sbc vstep+1
    sta vpos+1
    dex
    bpl @upward
@out:
    lda first_row
    cmp #$ff
    beq @none
    sec
    rts
@none:
    clc
    rts

; The colours of texture column A, one to a byte. Twelve bytes of it are taken whatever the picture's height: the
; rows never ask for a texel below it.
unpack:
    ldx reuon
    jne reu_column
    ; src = pic + 4 + stride * A, by quarter squares set up for this picture's stride
    tay
    sec
unpack_q1: lda sq_lo,y
unpack_r1: sbc nsq_lo+255,y
    tax
unpack_q2: lda sq_hi,y
unpack_r2: sbc nsq_hi+255,y
    tay
    txa
    clc
unpack_base_lo:
    adc #0
    sta src
    tya
unpack_base_hi:
    adc #0
    sta src+1
    ldy #0
    lda #$37
    sta $01             ; the cartridge; draw_one chose the bank
    .repeat TEXELS / 2, I
    .byte $b3, src      ; lax (src),y
    and #15
    sta colbuf + 2 * I + 1
    lda high_nibble,x
    sta colbuf + 2 * I
    iny
    .endrepeat
    lda #$35
    sta $01
    rts

; For the columns of the picture at pic with stride bytes to a column.
unpack_setup:
    lda stride
    sta unpack_q1+1
    sta unpack_q2+1
    eor #$ff
    sta unpack_r1+1
    sta unpack_r2+1
    clc
    lda pic
    adc #4
    sta unpack_base_lo+1
    lda pic+1
    adc #0
    sta unpack_base_hi+1
    rts

; One column into the screen. The code runs from the first row that shows anything to a return put after the last.
; Which texel each half row shows is the same for every column of a picture: set_rows writes it into the code,
; where it is the zero page address the colour is fetched from.
ROWSIZE = 22
AT_VU    = 1            ; in a row: the operands set_rows writes, and the high bytes of the screen's address
AT_LOAD  = 4
AT_VL    = 12
AT_STORE = 21
.segment "DRAW"
column_code:
    .repeat 20, R
    ldy colbuf
    lda SCREEN0 + 40 * R,x
    and keep_hi,y
    ora put_hi,y
    ldy colbuf
    and keep_lo,y
    ora put_lo,y
    sta SCREEN0 + 40 * R,x
    .endrepeat
    rts
.assert * - column_code = 20 * ROWSIZE + 1, error, "ROWSIZE"

set_rows:
    clc
    .repeat 20, R
    lda vu + R
    adc #<colbuf        ; never carries: colbuf is in the zero page
    sta column_code + R * ROWSIZE + AT_VU
    lda vl + R
    adc #<colbuf
    sta column_code + R * ROWSIZE + AT_VL
    .endrepeat
    rts

.code
; Makes the column code write to the back screen: the two screens differ in one bit of every address.
.macro turn_bit at
    lda at,x
    eor #4
    sta at,x
.endmacro
aim_screen:
    lda back
    asl
    asl                 ; 0 or 4
    cmp aimed
    beq @done
    sta aimed
    ldx #9 * ROWSIZE
@row:
    turn_bit column_code + AT_LOAD
    turn_bit column_code + AT_STORE
    turn_bit column_code + 10 * ROWSIZE + AT_LOAD
    turn_bit column_code + 10 * ROWSIZE + AT_STORE
    txa
    sec
    sbc #ROWSIZE
    tax
    bcs @row
@done:
    rts

patch_end:
    ldx #<column_code
    ldy #>column_code
    stx tmp
    sty tmp+1
    ; enter at the first row
    lda first_row
    sta m
    lda #ROWSIZE
    jsr mul8
    clc
    lda tmp
    adc prod
    sta call_column+1
    lda tmp+1
    adc prod+1
    sta call_column+2
    ; leave after the last
    lda last_row
    clc
    adc #1
    sta m
    lda #ROWSIZE
    jsr mul8
    clc
    lda tmp
    adc prod
    sta patched+1
    sta restore+1
    lda tmp+1
    adc prod+1
    sta patched+2
    sta restore+2
    lda last_row
    cmp #19
    beq patch_end_done
    lda #$60            ; rts
patched:
    sta $ffff
patch_end_done:
    rts

unpatch_end:
    lda last_row
    cmp #19
    beq unpatch_end_done
    lda #$a4            ; ldy zero page
restore:
    sta $ffff
unpatch_end_done:
    rts

; ---- picking up -------------------------------------------------------------

; Thing X, tdx and tdz tiles from the player's tile, may be in reach. Takes it if so and wanted: carry set then.
touch:
    lda tdx
    ldy px
    jsr within
    bcs @no
    sta tmp+1
    lda tdz
    ldy pz
    jsr within
    bcs @no
    clc
    adc tmp+1
    bcs @no
    cmp #160            ; round off the corners
    bcs @no
    jmp take
@no:
    clc
    rts

; A: tiles from the player's tile, Y: the player's place within it. The distance to the middle of that tile, if less
; than 112 256ths (carry clear).
within:
    cmp #0
    bne @other
    tya
    sec
    sbc #128
    bcs @have
    eor #$ff
    adc #1
    jmp @have
@other:
    ; the middle of another tile is at least half a tile off: more than 112
    sec
    rts
@have:
    cmp #112
    rts

; Gives what thing X gives, if the player can use it: carry set then, and the thing is gone.
take:
    lda ln_give,x
    cmp #4
    bcs @notfood
    tay
    lda health
    cmp #100
    bcs @leave
    adc food-1,y
    cmp #100
    bcc @well
    lda #100
@well:
    sta health
    jmp @taken
@leave:
    clc
    rts
@notfood:
    cmp #6
    bcs @notammo
    tay
    lda ammo
    cmp #99
    bcs @leave
    lda rounds-4,y
    jsr add_ammo
    jmp @taken
@notammo:
    bne @notgun
    lda #6              ; the machine gun
    jsr add_ammo
    lda #2
    bne @take
@notgun:
    cmp #11
    bcs @life
    tay
    inc got_treasure
    lda worth-7,y
    jsr add_score
    jmp @taken
@life:
    bne @more
    inc got_treasure    ; counted among the treasure
    lda #100
    sta health
    lda #25
    jsr add_ammo
    inc lives
    bne @taken
@more:
    cmp #14
    bcs @exit
    sec
    sbc #11             ; 12 the gold key, 13 the silver: bits 0 and 1
    ora keys
    sta keys
    bne @taken
@exit:
    bne @chaingun
    lda next_floor
    jsr leave_for
    jmp @taken
@chaingun:
    cmp #15
    bne @gibs
    lda #6
    jsr add_ammo
    lda #3
@take:                  ; a better gun than any before is taken in hand
    cmp arsenal
    beq @taken
    bcc @taken
    sta arsenal
    sta chosen
    sta weapon
    bne @taken
@gibs:
    lda health          ; a last resort
    cmp #12
    bcc :+
    jmp @leave
:   inc health
@taken:
    jsr sfx_give
    lda #NOTHING
    sta ln_pic,x
    lda #0
    sta ln_give,x
    lda ln_idh,x
    bmi @dropped
    lda ln_idl,x
    and #7
    tay
    lda bit_of,y
    sta tmp+2
    lda ln_idh,x
    lsr
    lda ln_idl,x
    ror
    lsr
    lsr
    tay
    lda taken,y
    ora tmp+2
    sta taken,y
    bne @counted
@dropped:
    ldy ln_idl,x
    lda #NOTHING
    sta drop_pic,y
@counted:
    inc changed
    sec
    rts
food:   .byte 4, 10, 25
rounds: .byte 8, 4
worth:  .byte $01, $05, $10, $50       ; hundreds, in decimal

add_ammo:
    ldy ammo            ; with rounds again, back to the gun
    bne :+
    ldy chosen
    sty weapon
:   clc
    adc ammo
    cmp #99
    bcc @store
    lda #99
@store:
    sta ammo
    rts

; A: hundreds of points, in decimal. Keeps X.
add_score:
    sed
    clc
    adc score+1
    sta score+1
    lda score+2
    adc #0
    sta score+2
    cld
    cmp next_life
    bcc @done
    inc lives
    sed
    lda next_life
    clc
    adc #$04
    sta next_life
    cld
@done:
    rts
