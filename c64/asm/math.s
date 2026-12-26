; Multiplications, from tables of quarter squares: a * b = sq(a + b) - sq(|a - b|), with sq(n) = n * n / 4.
; The tables are not in the file: make_squares builds them at start.

.segment "SQUARES"
sq_lo:  .res 512
sq_hi:  .res 512
nsq_lo: .res 512        ; the same, centred: nsq[i] = sq(i - 255)
nsq_hi: .res 512

.segment "HIGHNIBBLE"
high_nibble: .res 256   ; n / 16

; Run once, after the file's blocks have been moved out of where the tables go.
.segment "REUINIT"
make_squares:
    ; tmp: n * n in three bytes, val: n
    lda #0
    sta tmp
    sta tmp+1
    sta tmp+2
    sta val
    sta val+1
    sta sq_lo           ; (the loop starts at n = 0, so this is only for the reader)
@next:
    lda tmp+2
    lsr
    sta res+1
    lda tmp+1
    ror
    sta res
    lda tmp
    ror
    lsr res+1
    ror res
    ror
    ; A: n * n / 4, low byte; res: its high byte
    ldx val
    ldy val+1
    bne @upper
    sta sq_lo,x
    lda res
    sta sq_hi,x
    jmp @add
@upper:
    sta sq_lo+256,x
    lda res
    sta sq_hi+256,x
@add:
    ; (n + 1)^2 = n^2 + 2n + 1
    lda val
    sec
    rol
    sta res
    lda val+1
    rol
    sta res+1
    clc
    lda tmp
    adc res
    sta tmp
    lda tmp+1
    adc res+1
    sta tmp+1
    bcc :+
    inc tmp+2
:   inc val
    bne @next
    inc val+1
    lda val+1
    cmp #2
    bne @next
    ; nsq[i] = sq(|i - 255|): from 255 down and up together
    ldx #0
    ldy #255
@low:                   ; i = 0..255: sq(255 - i)
    lda sq_lo,y
    sta nsq_lo,x
    lda sq_hi,y
    sta nsq_hi,x
    inx
    dey
    cpx #0
    bne @low
    ldx #0
@high:                  ; i = 256..511: sq(i - 255) = sq(x + 1)
    lda sq_lo+1,x
    sta nsq_lo+256,x
    lda sq_hi+1,x
    sta nsq_hi+256,x
    inx
    bne @high
    ldx #0
@nibble:
    txa
    lsr
    lsr
    lsr
    lsr
    sta high_nibble,x
    inx
    bne @nibble
    rts
.code

; prod = A * m, by quarter squares. Keeps X.
mul8:
    sta a1
    sec
    sbc m
    bcs @positive
    eor #$ff
    adc #1
@positive:
    tay
    stx tmp+3
    lda a1
    clc
    adc m
    tax
    bcs @big
    lda sq_lo,x
    sec
    sbc sq_lo,y
    sta prod
    lda sq_hi,x
    sbc sq_hi,y
    sta prod+1
    ldx tmp+3
    rts
@big:
    lda sq_lo+256,x
    sec
    sbc sq_lo,y
    sta prod
    lda sq_hi+256,x
    sbc sq_hi,y
    sta prod+1
    ldx tmp+3
    rts

; res = val * m / 256. Keeps X. The factor m is written into the low bytes of the table addresses, so that
; each product is two table reads apart: a * m = sq(a + m) - sq(a - m).
mul16:
    lda m
    sta p1+1
    sta p2+1
    sta p3+1
    sta p4+1
    eor #$ff
    sta n1+1
    sta n2+1
    sta n3+1
    sta n4+1
    ldy val
    sec
p1: lda sq_lo,y
n1: sbc nsq_lo,y
p2: lda sq_hi,y
n2: sbc nsq_hi,y
    sta res
    ldy val+1
    sec
p3: lda sq_lo,y
n3: sbc nsq_lo,y
    sta res+1
p4: lda sq_hi,y
n4: sbc nsq_hi,y
    tay
    lda res+1
    clc
    adc res
    sta res
    tya
    adc #0
    sta res+1
    rts

; The multiplications of a ray, apart from mul16 so that their operands are where they are used and nothing has to
; be copied into val first. res = value * factor / 256, keeping X, as mul16.
.macro product value
    ldy value
    sec
q1: lda sq_lo,y
r1: sbc nsq_lo+255,y
q2: lda sq_hi,y
r2: sbc nsq_hi+255,y
    sta res
    ldy value+1
    sec
q3: lda sq_lo,y
r3: sbc nsq_lo+255,y
    sta res+1
q4: lda sq_hi,y
r4: sbc nsq_hi+255,y
    tay
    lda res+1
    clc
    adc res
    sta res
    tya
    adc #0
    sta res+1
    rts
.endmacro

.macro factor
    sta q1+1
    sta q2+1
    sta q3+1
    sta q4+1
    eor #$ff
    sta r1+1
    sta r2+1
    sta r3+1
    sta r4+1
.endmacro

.segment "CODETOP"
; The way to the first boundary: A is where the player is within his tile, which changes only with the player and
; the ray's quadrant, so the factor is mostly the last ray's.
.macro side_mul value
    .local now, go
now:
    cmp #0              ; the factor the operands below are set for
    beq go
    sta now+1
    factor
go:
    product value
.endmacro

.proc side_x_mul
    side_mul dx
.endproc
.proc side_z_mul
    side_mul dz
.endproc

; res = dist * m / 256
.proc dist_mul
    lda m
    factor
    product dist
.endproc
.code
