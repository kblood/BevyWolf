; Multiplications, from tables of quarter squares: a * b = sq(a + b) - sq(|a - b|), with sq(n) = n * n / 4.
; The tables are not in the file: make_squares builds them at start.

.segment "SQUARES"
sq_lo:  .res 512
sq_hi:  .res 512
nsq_lo: .res 512        ; the same, centred: nsq[i] = sq(i - 255)
nsq_hi: .res 512

.segment "HIGHNIBBLE"
high_nibble: .res 256   ; n / 16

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
