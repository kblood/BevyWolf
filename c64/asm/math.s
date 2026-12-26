; Multiplications, from tables of quarter squares.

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
