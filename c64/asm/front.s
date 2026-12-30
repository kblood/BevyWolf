; The front end: title, menus, the statistics between floors, high scores.
;
; Its code is an overlay: copied from its bank over the wall painters when it is wanted, and the painters copied back
; from the program's banks afterwards. The wall textures are left alone, so a game goes on where it was. The overlay
; lies where BASIC is seen whenever the cartridge is, so what reads the cartridge is here below it, in CODE.
;
; The screens are made by convert/src/menus.rs: high resolution pictures with two colours to a cell. A line is chosen
; by giving its cells another foreground.

SLOTS = 3               ; games a disk holds

FE_TITLE = 0
FE_MENU  = 1        ; the game is stopped, and may go on
FE_TALLY = 2        ; a floor is f_left
FE_OVER  = 3        ; no life f_left

SCORES   = 7        ; lines of the table of high scores
NAME     = 8        ; letters in a name
ENTRY    = NAME + 4 ; a name, the score's three bytes and the floor

; zero page the game has no use for meanwhile
cp    = sx
bp    = mp
pp    = dist
glyph = sidex
text  = sidez

LETTERBUF = $bc00   ; the font, 64 letters
PATCHBUF  = $be00   ; cells to be drawn: faces, big digits
FACE_COL  = 31      ; where the face of the difficulty stands, in cells
FACE_ROW  = 10

; inks
I_PLAIN  = 15
I_LIT    = 1
I_DIM    = 11
I_HEAD   = 7

.segment "BSS"
in_front:    .res 1     ; not nought while the front end runs, for the checks on the PC
fe_why:      .res 1
skill:       .res 1     ; 0 to 3
got_treasure: .res 1
play_tics:   .res 1     ; this floor's time: 50ths, and seconds
play_secs:   .res 2
held:        .res 1     ; how long fire alone has been held
stopkey:     .res 1
stop_was:    .res 1
scores_made: .res 1
table:       .res SCORES * ENTRY
.if OWNTITLE
pal_tried:   .res 1     ; the Command Interface has been asked
pal_can:     .res 1     ; not nought: this machine's colours can be set
pal_now:     .res 1     ; whose colours are set: 1 the title's, 2 the game's, 0 none of ours
pal_got:     .res 1
pal_said:    .res 1
pal_status:  .res 2
pal_state:   .res 1
pal_wait:    .res 2
.endif

; ---- what stays below the overlay ---------------------------------------------

.import __MENU_LOAD__, __MENU_SIZE__, __PAINT_LOAD__, __PAINT_RUN__, __PAINT_SIZE__

.code
; Bank A shown, from where val says.
cart_open:
    sta rombank
    sta BANKREG
    lda #$37
    sta $01
    rts

; The next byte, in A, the bank open. Keeps Y.
cart_byte:
    sty tmp+2
    ldy #0
    lda (val),y
    inc val
    bne @done
    inc val+1
    ldy val+1
    cpy #$a0
    bne @done
    ldy #$80
    sty val+1
    inc rombank
    ldy rombank
    sty BANKREG
@done:
    ldy tmp+2
    rts

cart_put:
    ldy #0
    sta (res),y
    inc res
    bne :+
    inc res+1
:   rts

; A bank, val where in it, res where to, tmp how many.
cart_copy:
    jsr cart_open
@next:
    lda tmp
    ora tmp+1
    beq @done
    jsr cart_byte
    jsr cart_put
    lda tmp
    bne :+
    dec tmp+1
:   dec tmp
    jmp @next
@done:
    rom_out
    rts

; The same, packed (convert/src/menus.rs): a byte below 128 and that many bytes as they are, or 126 + how often the
; next one comes; nought ends.
cart_unpack:
    jsr cart_open
@next:
    jsr cart_byte
    cmp #0
    beq @done
    bmi @run
    sta tmp
@literal:
    jsr cart_byte
    jsr cart_put
    dec tmp
    bne @literal
    beq @next
@run:
    sec
    sbc #126
    sta tmp
    jsr cart_byte
@again:
    jsr cart_put        ; keeps A
    dec tmp
    bne @again
    beq @next
@done:
    rom_out
    rts

; The painters back where they belong: from the program as it lies on the cartridge.
PAINT_AT = __PAINT_LOAD__ - __FILE_START__
painters_back:
    lda #<($8000 + (PAINT_AT .mod 8192))
    sta val
    lda #>($8000 + (PAINT_AT .mod 8192))
    sta val+1
    lda #<__PAINT_RUN__
    sta res
    lda #>__PAINT_RUN__
    sta res+1
    lda #<__PAINT_SIZE__
    sta tmp
    lda #>__PAINT_SIZE__
    sta tmp+1
    lda #<(IMAGE_BANK + (PAINT_AT / 8192))
    jmp cart_copy

; The front end, for reason A. Carry set: floor A is to be loaded. Clear: the game goes on.
front:
    sta fe_why
    sei
    lda #$0b
    sta $d011
    lda #0
    sta $d015
    sta pending
    lda #1
    sta in_front
    lda #<$8000
    sta val
    lda #>$8000
    sta val+1
    lda #<__MENU_RUN__
    sta res
    lda #>__MENU_RUN__
    sta res+1
    lda #<__MENU_SIZE__
    sta tmp
    lda #>__MENU_SIZE__
    sta tmp+1
    lda #OVERLAY_BANK
    jsr cart_copy
    lda #1
    sta $d019
    cli
    jsr fe_entry
    php
    pha
    sei
    lda #$0b
    sta $d011
    lda #0
    sta $d015
    sta $d020
    sta held
    lda #1              ; what is down now is not a new press
    sta stop_was
    sta trigger
    sta using
    sta space_was
    sta right_was
    jsr painters_back
    pla
    plp
    ldx #0
    stx in_front
    bcs @floor
    jsr view_again
    cli
    clc
@floor:
    rts

; The game's own screen again, as it was.
view_again:
    jsr view_bitmap
    lda #<BARMAP_AT
    sta val
    lda #>BARMAP_AT
    sta val+1
    lda #<(BITMAP + 20 * 320)
    sta res
    lda #>(BITMAP + 20 * 320)
    sta res+1
    lda #<1600
    sta tmp
    lda #>1600
    sta tmp+1
    lda #BARMAP_BANK
    jsr cart_copy
    ldx #79
    lda #$ff
@old:
    sta oldp,x
    sta oldt,x
    dex
    bpl @old
    sta castfor+1
    jsr fresh_screens
    jsr hud_reset
    jsr gun_reset
    jsr input_still
    lda frames
    sta last
    lda lv_music
    jsr play_song
    lda #$08
    sta $d018
    lda #$3b
    sta $d011
    lda #1
    sta $d019
    rts

; The mouse's way while the game stood still is forgotten.
input_still:
    lda #0
    sta mouse_dx
    sta mouse_dx+1
    sta mouse_dy
    sta mouse_dy+1
    rts

; Carry set if the player asks for the menu: Run/Stop, both mouse buttons, or with a joystick alone, fire held for three
; seconds with nobody in the sights.
menu_wanted:
    lda stopkey
    beq @up
    ldx stop_was
    bne @others
    sta stop_was
    sec
    rts
@up:
    sta stop_was
@others:
    lda buttons
    and #$11
    cmp #$11
    beq @yes
    lda u
    and #$1f
    cmp #16
    bne @not
    lda target
    cmp #NOBODY
    bne @not
    lda held
    clc
    adc steps
    sta held
    cmp #150
    bcs @yes
    clc
    rts
@yes:
    lda #0
    sta held
    sec
    rts
@not:
    lda #0
    sta held
    clc
    rts

; The floor's time goes on.
clock_floor:
    lda play_tics
    clc
    adc ticks
    cmp #50
    bcc @store
    sbc #50
    inc play_secs
    bne @store
    inc play_secs+1
@store:
    sta play_tics
    rts

; ---- the overlay ------------------------------------------------------------

.import __MENU_RUN__

.segment "MENU"

fe_entry:
    jsr setup
    lda fe_why
    cmp #FE_MENU
    bne :+
    jmp ingame
:   cmp #FE_TALLY
    bne :+
    jmp tally
:   cmp #FE_OVER
    bne title
    jsr song_scores
    jsr new_score
    ; fall into title

title:
    lda #SONG_TITLE
    jsr play_song
    ldx #S_TITLE
    jsr show
@wait:
    jsr events
    lda ev
    and #16 + 32
    beq @wait
    lda #0
    sta playing
    jmp main_menu

; From the game: the menu, with the game behind it.
ingame:
    lda #1
    sta playing
    jmp main_menu

; ---- the main menu ------------------------------------------------------------

M_NEW     = 0
M_SOUND   = 1
M_CONTROL = 2
M_LOAD    = 3
M_SAVE    = 4
M_SCORES  = 5
M_END     = 6
M_BACK    = 7

main_menu:
    lda #SONG_MENU
    jsr play_song
    ldx #S_MENU
    jsr show
    ; without a game there is nothing to save, end or go back to
    ldx #M_BACK
@enable:
    lda #1
    sta enabled,x
    dex
    bpl @enable
    lda playing
    sta enabled+M_SAVE
    bne :+
    lda #0
    sta enabled+M_END
    sta enabled+M_BACK
:   lda #M_NEW
    ldx playing
    beq :+
    lda #M_BACK
:   sta pick
    ldx #L_MAIN
    jsr list_at
    lda pick
    bcc @chosen
    lda playing
    bne resume
    jmp title
@chosen:
    cmp #M_NEW
    beq episodes
    cmp #M_LOAD
    bne *+5
    jmp load_menu
    cmp #M_SAVE
    bne *+5
    jmp save_menu
    cmp #M_SOUND
    bne :+
    jsr options
    jmp main_menu
:   cmp #M_CONTROL
    bne :+
    jsr controls
    jmp main_menu
:   cmp #M_SCORES
    bne :+
    jsr show_scores
    jsr any_key
    jmp main_menu
:   cmp #M_END
    bne :+
    jmp end_game
:   cmp #M_BACK
    bne main_menu
resume:
    clc
    rts

end_game:
    lda #<sure
    ldy #>sure
    ldx #23
    jsr message
@wait:
    jsr events
    lda ev
    and #32
    bne @no
    lda ev
    and #16
    beq @wait
    jsr song_scores
    jsr new_score
    jmp title
@no:
    jmp main_menu

episodes:
    ldx #S_EPISODE
    jsr show
    ldx #5
@enable:
    lda #0
    cpx #(FLOORS / 10)
    bcs :+
    lda #1
:   sta enabled,x
    dex
    bpl @enable
    lda #1
    sta enabled         ; data with fewer than ten floors has its one
    ldx #L_EPISODE
    jsr list
    bcc :+
    jmp main_menu
:   lda pick
    sta episode

    ldx #S_SKILL
    jsr show
    lda #<SKILLFACES_AT
    ldy #>SKILLFACES_AT
    ldx #SKILLFACES_BANK
    jsr to_patches
    ldx #3
    lda #1
@all:
    sta enabled,x
    dex
    bpl @all
    lda #2              ; "Bring 'em on!" to begin with
    sta pick
    ldx #L_SKILL
    jsr list_at
    bcs episodes
    lda pick
    sta skill
    jsr player_reset
    lda episode
    asl
    asl
    adc episode         ; five times
    asl
    sec
    rts

load_menu:
    lda #0
    jsr choose_slot
    bcs @back
    lda #<loading
    ldy #>loading
    ldx #19
    jsr message
    jsr load_game
    bcs *+5
    jmp resume
    jsr setup           ; a floor may have been loaded: the cursor's place was its
    jsr disk_failed
@back:
    jmp main_menu

save_menu:
    lda #1
    jsr choose_slot
    bcs @back
    lda #<saving_
    ldy #>saving_
    ldx #19
    jsr message
    jsr save_game
    bcs *+5
    jmp resume
    jsr disk_failed
@back:
    jmp main_menu

disk_failed:
    ldx #S_SAVE
    jsr show
    lda #<failed
    ldy #>failed
    ldx #12
    jsr message
    jmp any_key

; The slots, for loading (A = 0) or saving (1): carry clear and slot_ the one chosen, or carry set to go back.
choose_slot:
    sta saving
    ldx #S_LOAD
    lda saving
    beq :+
    ldx #S_SAVE
:   jsr show
    jsr look_slots
    bcc @drive
    lda #<nodrive
    ldy #>nodrive
    ldx #12
    jsr message
    jsr any_key
    sec
    rts
@drive:
    lda #0
    sta line
@line:
    lda line
    asl
    clc
    adc #10
    sta row
    lda #8
    sta col
    lda #I_PLAIN * 16 + 9
    sta ink
    lda line
    clc
    adc #'1'
    jsr letter
    inc col
    inc col
    ldx line
    lda saving
    sta enabled,x
    lda slot_floor,x
    bmi @fe_empty
    lda #1
    sta enabled,x
    lda slot_floor,x
    jsr print_floor
    inc col
    inc col
    ldx line
    lda slot_skill,x
    asl
    tax
    lda skill_names,x
    ldy skill_names+1,x
    jsr print
    jmp @next
@fe_empty:
    lda #<fe_empty
    ldy #>fe_empty
    jsr print
@next:
    inc line
    lda line
    cmp #SLOTS
    bne @line
    lda #16
    sta row
    lda #8
    sta col
    lda #<back_
    ldy #>back_
    jsr print
    lda #1
    sta enabled+SLOTS
    ldx #L_SLOTS
    jsr list
    bcs @done
    lda pick
    cmp #SLOTS
    beq @back
    sta slot_
    clc
    rts
@back:
    sec
@done:
    rts

saving:     .byte 0
loading:    .byte " LOADING... ", 0
saving_:    .byte " SAVING...  ", 0
failed:     .byte " THE DISK DID NOT TAKE IT ", 0
nodrive:    .byte " NO DISK IN DRIVE 8 ", 0
fe_empty:      .byte "- EMPTY -", 0
back_:      .byte "BACK", 0
skill_names: .word skill0, skill1, skill2, skill3
skill0:     .byte "CAN I PLAY", 0
skill1:     .byte "DON'T HURT", 0
skill2:     .byte "BRING 'EM", 0
skill3:     .byte "DEATH", 0

; ---- options ------------------------------------------------------------------

options:
    ldx #S_OPTIONS
    jsr show
    lda #1
    sta enabled
    sta enabled+1
    sta enabled+2
    lda #0
    sta pick
@again:
    lda #9
    sta row
    lda fx_on
    jsr on_off
    lda #12
    sta row
    lda tunes_on
    jsr on_off
    ldx #L_OPTIONS
    jsr list_at
    bcs @done
    lda pick
    beq @effects
    cmp #1
    bne @done
    lda tunes_on
    eor #1
    sta tunes_on
    beq @quiet
    lda #$ff
    sta song
    lda #SONG_MENU
    jsr play_song
    jmp @again
@quiet:
    sei
    lda #0
    sta song_bank
    jsr sound_hush
    cli
    jmp @again
@effects:
    lda fx_on
    eor #1
    sta fx_on
    lda #SND_SELECT
    jsr play_sfx
    jmp @again
@done:
    rts

on_off:
    pha
    lda #26
    sta col
    lda #I_HEAD * 16 + 9
    sta ink
    pla
    beq :+
    lda #<word_on
    ldy #>word_on
    jmp print
:   lda #<word_off
    ldy #>word_off
    jmp print

controls:
    ldx #S_CONTROLS
    jsr show
    ; fall into any_key

any_key:
    jsr events
    lda ev
    and #16 + 32
    beq any_key
    lda #SND_BACK
    jmp play_sfx

song_scores:
    lda #SONG_SCORES
    jmp play_song

; ---- a list to choose from ------------------------------------------------------

; List X from its first line: carry clear and pick the line chosen, or carry set to go back.
list:
    lda #0
    sta pick
list_at:
    stx which
    ; a line that cannot be chosen: on to one that can
    ldx pick
    lda enabled,x
    bne :+
    jsr next_line
:
@draw:
    jsr tint_all
@wait:
    jsr events
    lda ev
    and #1
    beq :+
    jsr previous_line
    jmp @moved
:   lda ev
    and #2
    beq :+
    jsr next_line
    jmp @moved
:   lda ev
    and #16
    bne @chosen
    lda ev
    and #32
    beq @wait
    lda #SND_BACK
    jsr play_sfx
    jsr no_cursor
    sec
    rts
@moved:
    lda #SND_MOVE
    jsr play_sfx
    jmp @draw
@chosen:
    lda #SND_SELECT
    jsr play_sfx
    jsr no_cursor
    clc
    rts

next_line:
    ldx which
    ldy pick
@step:
    iny
    tya
    cmp list_items,x
    bcc :+
    ldy #0
:   lda enabled,y
    beq @step
    sty pick
    rts

previous_line:
    ldx which
    ldy pick
@step:
    dey
    bpl :+
    ldy list_items,x
    dey
:   lda enabled,y
    beq @step
    sty pick
    rts

; Every line its ink, the gun at the one stood on, and what else goes with that.
tint_all:
    ldx which
    lda list_row,x
    sta row
    lda #0
    sta item
@item:
    ldy item
    lda enabled,y
    beq @dim
    lda #I_PLAIN * 16
    cpy pick
    bne @have
    lda #I_LIT * 16
    bne @have
@dim:
    lda #I_DIM * 16
@have:
    sta ink
    ldx which
    lda list_height,x
    sta count_rows
    lda row
    pha
@line:
    jsr row_colours
    ldx which
    ldy list_col,x
    lda list_width,x
    tax
@cell:
    lda (cp),y
    and #$0f
    ora ink
    sta (cp),y
    iny
    dex
    bne @cell
    inc row
    dec count_rows
    bne @line
    pla
    ldx which
    clc
    adc list_step,x
    sta row
    inc item
    lda item
    cmp list_items,x
    bne @item
    ; the gun: beside the line stood on
    lda pick
    ldy list_step,x
    jsr times
    clc
    adc list_row,x
    asl
    asl
    asl
    clc
    adc #50 - 2
    sta $d001
    lda list_x,x
    sta $d000
    lda #1
    sta $d015
    cpx #L_SKILL
    bne @done
    ; the face that goes with the skill, and for the easiest the knob of its dummy
    ldy #1
    lda pick
    bne :+
    ldy #3
:   sty $d015
    ldy #108
    jsr times16
    lda #FACE_COL
    sta col
    lda #FACE_ROW
    sta row
    lda #3
    sta wide
    lda #4
    sta high
    jmp draw_patch
@done:
    rts

no_cursor:
    lda #0
    sta $d015
    rts

; A times Y, both small.
times:
    sta f_factor
    lda #0
:   dey
    bmi :+
    clc
    adc f_factor
    bne :-
    beq :-
:   rts

; pp = PATCHBUF + A * Y.
times16:
    sta f_factor
    sty f_factor+1
    lda #<PATCHBUF
    sta pp
    lda #>PATCHBUF
    sta pp+1
:   dec f_factor
    bmi :+
    lda pp
    clc
    adc f_factor+1
    sta pp
    bcc :-
    inc pp+1
    bne :-
:   rts

; the lists: main, episodes, skills, options
L_MAIN    = 0
L_EPISODE = 1
L_SKILL   = 2
L_OPTIONS = 3
L_SLOTS   = 4
list_items:  .byte 8, 6, 4, 3, 4
list_row:    .byte 6, 3, 10, 8, 10
list_step:   .byte 2, 3, 2, 3, 2
list_height: .byte 2, 2, 2, 2, 1
list_col:    .byte 13, 12, 9, 10, 7
list_width:  .byte 16, 27, 22, 15, 26
list_x:      .byte 24 + 72, 24 + 12, 24 + 44, 24 + 52, 24 + 34

; ---- the screen ----------------------------------------------------------------

S_TITLE    = 0
S_MENU     = 1
S_EPISODE  = 2
S_SKILL    = 3
S_OPTIONS  = 4
S_CONTROLS = 5
S_SCORES   = 6
S_TALLY    = 7
S_SECRET   = 8
S_VICTORY  = 9
S_LOAD     = 10
S_SAVE     = 11

screen_bank: .byte TITLE_BANK, MAINMENU_BANK, EPISODE_BANK, SKILL_BANK, OPTIONS_BANK, CONTROLS_BANK, SCORES_BANK, TALLY_BANK, SECRET_BANK, VICTORY_BANK, LOAD_BANK, SAVE_BANK
screen_lo: .byte <TITLE_AT, <MAINMENU_AT, <EPISODE_AT, <SKILL_AT, <OPTIONS_AT, <CONTROLS_AT, <SCORES_AT, <TALLY_AT, <SECRET_AT, <VICTORY_AT, <LOAD_AT, <SAVE_AT
screen_hi: .byte >TITLE_AT, >MAINMENU_AT, >EPISODE_AT, >SKILL_AT, >OPTIONS_AT, >CONTROLS_AT, >SCORES_AT, >TALLY_AT, >SECRET_AT, >VICTORY_AT, >LOAD_AT, >SAVE_AT
screen_border: .byte 0, 2, 2, 2, 2, 2, 2, 11, 11, 11, 2, 2

; Screen X. The picture is dark while it is unpacked.
show:
    stx which_screen
    lda #$0b
    sta $d011
    lda #0
    sta $d015
.if OWNTITLE
    jsr pal_for_screen
    ldx which_screen
    cpx #S_TITLE
    bne @plain
    lda pal_now
    beq @plain
    lda #<TITLEOWN_AT   ; the picture that goes with its own colours
    sta val
    lda #>TITLEOWN_AT
    sta val+1
    lda #TITLEOWN_BANK
    sta pal_said
    jmp @unpack
@plain:
    lda screen_bank,x
    sta pal_said
.endif
    lda screen_lo,x
    sta val
    lda screen_hi,x
    sta val+1
@unpack:
    lda #<BITMAP
    sta res
    lda #>BITMAP
    sta res+1
.if OWNTITLE
    lda pal_said
.else
    lda screen_bank,x
.endif
    jsr cart_unpack     ; the colours follow: val and the bank stay where the picture ended
    lda #<SCREEN0
    sta res
    lda #>SCREEN0
    sta res+1
    lda rombank
    jsr cart_unpack
    ldx which_screen
    lda screen_border,x
    sta $d020
    lda #$08
    sta $d018
    lda #$3b
    sta $d011
    rts

.if OWNTITLE
; ---- a C64 Ultimate's colours ------------------------------------------------
; The Command Interface, target 4 (firmware 1.2.0 on): $51 reads the sixteen colours as 48 bytes of red, green and
; blue, $52 sets them, $54 goes back to the firmware's. Without it, or on any other machine, nothing is changed and
; the usual title picture is shown.

UCI_CONTROL = $df1c     ; written: control; read: status
UCI_COMMAND = $df1d     ; written: command; read: $c9 when the interface is there
UCI_REPLY   = $df1e
UCI_TEXT    = $df1f

; Once after the start: can the colours be read, and so set?
pal_init:
    lda pal_tried
    bne @done
    inc pal_tried
    lda UCI_COMMAND
    cmp #$c9
    bne @done
    ; reset while our colours were set, they are still there: back to the firmware's before they are read
    lda #$54
    jsr pal_command
    bcs @done
    jsr pal_read
    bcs @done
    inc pal_can
@done:
    rts

; Can the colours be read? Carry set: no.
pal_read:
    lda #$51
    jsr pal_command
    bcs @no
    lda pal_got
    cmp #48
    bne @no
    clc
    rts
@no:
    sec
    rts

; Our colours into PATCHBUF: A is 1 for the title's, 2 for the game's.
pal_ours:
    cmp #1
    bne @game
    lda #<TITLEPAL_AT
    sta val
    lda #>TITLEPAL_AT
    ldx #TITLEPAL_BANK
    bne @from           ; a bank of data is never nought
@game:
    lda #<GAMEPAL_AT
    sta val
    lda #>GAMEPAL_AT
    ldx #GAMEPAL_BANK
@from:
    sta val+1
    stx rombank
    lda #<PATCHBUF
    sta res
    lda #>PATCHBUF
    sta res+1
    lda #48
    sta tmp
    lda #0
    sta tmp+1
    lda rombank
    jmp cart_copy

; Screen which_screen is coming: its colours, the title's for the title and the game's for all others. The game
; itself takes over the last screen's. The screen is dark, and is all border while they change.
pal_for_screen:
    lda pal_can
    beq @done
    lda #2
    ldx which_screen
    cpx #S_TITLE
    bne :+
    lda #1
:   cmp pal_now
    beq @done
    sta pal_now
    lda #0
    sta $d020
    ldx #2              ; dark from the next picture on
@picture:
    lda $d012
    cmp #251
    beq @picture
@line:
    lda $d012
    cmp #251
    bne @line
    dex
    bne @picture
    lda pal_now
    jsr pal_ours
    lda #$52
    jsr pal_command
    bcc @done
    lda #$54            ; refused: the firmware's colours, the usual pictures, and no more of this
    jsr pal_command
    lda #0
    sta pal_now
    sta pal_can
@done:
    rts

; Command A to target 4; $52 sends the 48 bytes at PATCHBUF, and an answer lands there, pal_got its length.
; Carry clear: the answer was "00".
pal_command:
    pha
    lda UCI_CONTROL
    and #$31            ; idle, and nothing pushed
    beq @idle
    lda #$04            ; abort what was under way
    sta UCI_CONTROL
    jsr pal_timer
@abort:
    lda UCI_CONTROL
    and #$31
    beq @idle
    jsr pal_tick
    bne @abort
    pla
    sec
    rts
@idle:
    lda #$08            ; clear the error flag
    sta UCI_CONTROL
    lda #4
    sta UCI_COMMAND
    pla
    sta UCI_COMMAND
    cmp #$52
    bne @push
    ldx #0
@send:
    lda PATCHBUF,x
    sta UCI_COMMAND
    inx
    cpx #48
    bne @send
@push:
    lda #$01
    sta UCI_CONTROL
    lda #0
    sta pal_got
    sta pal_said
    sta pal_status
@round:
    jsr pal_timer
@busy:
    lda UCI_CONTROL
    and #$30
    cmp #$10
    bne @answer
    jsr pal_tick
    bne @busy
    beq @give_up
@answer:
    sta pal_state
@data:
    bit UCI_CONTROL     ; N: a byte of the answer waits
    bpl @text
    lda UCI_REPLY
    ldx pal_got
    cpx #48
    bcs @data
    sta PATCHBUF,x
    inc pal_got
    bne @data
@text:
    bit UCI_CONTROL     ; V: a byte of the status text waits
    bvc @read
    lda UCI_TEXT
    ldx pal_said
    cpx #2
    bcs @text
    sta pal_status,x
    inc pal_said
    bne @text
@read:
    lda pal_state
    beq @end
    lda #$02            ; accept, and wait for it to be taken
    sta UCI_CONTROL
    jsr pal_timer
@taken:
    lda UCI_CONTROL
    and #$02
    beq @next
    jsr pal_tick
    bne @taken
    beq @give_up
@next:
    lda pal_state
    cmp #$30            ; more to come
    beq @round
@end:
    lda pal_status
    cmp #'0'
    bne @wrong
    lda pal_status+1
    cmp #'0'
    bne @wrong
    clc
    rts
@give_up:
    lda #$04
    sta UCI_CONTROL
@wrong:
    sec
    rts

; Some seconds at 1 MHz. pal_tick: Z set when they are over.
pal_timer:
    lda #0
    sta pal_wait
    lda #0
    sta pal_wait+1
    lda #8
    sta pal_ticks
    rts
pal_tick:
    dec pal_wait
    bne @more
    dec pal_wait+1
    bne @more
    dec pal_ticks
    rts
@more:
    lda #1
    rts
pal_ticks:  .byte 0
.endif

; The font and the gun, and the table of scores the first time.
setup:
.if OWNTITLE
    jsr pal_init
.endif
    lda #<LETTERS_AT
    sta val
    lda #>LETTERS_AT
    sta val+1
    lda #<LETTERBUF
    sta res
    lda #>LETTERBUF
    sta res+1
    lda #<512
    sta tmp
    lda #>512
    sta tmp+1
    lda #LETTERS_BANK
    jsr cart_copy
    lda #<CURSOR_AT
    sta val
    lda #>CURSOR_AT
    sta val+1
    lda #<$4800
    sta res
    lda #>$4800
    sta res+1
    lda #128            ; the gun, and behind it the knob of the baby's dummy
    sta tmp
    lda #0
    sta tmp+1
    lda #CURSOR_BANK
    jsr cart_copy
    lda #$20            ; $4800, in blocks of 64
    sta SCREEN0 + $3f8
    lda #$21
    sta SCREEN0 + $3f9
    lda #<(24 + FACE_COL * 8)   ; sprite 1 over the face of the difficulty, right of column 255
    sta $d002
    lda #50 + FACE_ROW * 8 + DUMMY_TOP
    sta $d003
    lda #7
    sta $d028
    lda #2
    sta $d010
    lda #0
    sta $d017
    sta $d01b
    sta $d01c
    sta $d01d
    lda #I_PLAIN
    sta $d027
    lda #$ff
    sta before          ; what is held on the way in is not a new press
    jsr input_still
    lda scores_made
    bne @done
    inc scores_made
    ldx #0
@entry:
    ldy #0
@letter:
    lda empty_entry,y
    sta table,x
    inx
    iny
    cpy #ENTRY
    bne @letter
    cpx #SCORES * ENTRY
    bne @entry
    jsr load_scores
@done:
    rts

; 512 bytes at AY in bank X to the cells to be drawn.
to_patches:
    sta val
    sty val+1
    lda #<PATCHBUF
    sta res
    lda #>PATCHBUF
    sta res+1
    lda #<512
    sta tmp
    lda #>512
    sta tmp+1
    txa
    jmp cart_copy

; cp: the screen memory's row `row`.
row_colours:
    ldy row
    lda row_lo_,y
    sta cp
    lda row_hi_,y
    clc
    adc #>SCREEN0
    sta cp+1
    rts

; cp and bp: the cell at col, row.
cell_at:
    jsr row_colours
    ; the bitmap: eight times as far
    lda cp
    sta bp
    lda cp+1
    sec
    sbc #>SCREEN0
    sta bp+1
    asl bp
    rol bp+1
    asl bp
    rol bp+1
    asl bp
    rol bp+1
    lda bp+1
    clc
    adc #>BITMAP
    sta bp+1
    lda col
    ldx #0
    stx f_factor
    asl
    asl
    rol f_factor
    asl
    rol f_factor
    clc
    adc bp
    sta bp
    lda bp+1
    adc f_factor
    sta bp+1
    lda cp
    clc
    adc col
    sta cp
    bcc :+
    inc cp+1
:   rts

row_lo_: .repeat 25, I
    .byte <(I * 40)
    .endrepeat
row_hi_: .repeat 25, I
    .byte >(I * 40)
    .endrepeat

; wide by high cells from pp, nine bytes each, to col, row. Moves pp on.
draw_patch:
    lda col
    sta col_from
    lda row
    pha
    lda wide
    sta across
@cell:
    jsr cell_at
    ldy #7
@byte:
    lda (pp),y
    sta (bp),y
    dey
    bpl @byte
    ldy #8
    lda (pp),y
    ldy #0
    sta (cp),y
    lda pp
    clc
    adc #9
    sta pp
    bcc :+
    inc pp+1
:   inc col
    dec across
    bne @cell
    lda wide
    sta across
    lda col_from
    sta col
    inc row
    dec high
    bne @cell
    pla
    sta row
    rts

; Letter A (from space to underscore) at col, row in ink; col moves on.
letter:
    sec
    sbc #32
    sta glyph
    lda #0
    sta glyph+1
    asl glyph
    rol glyph+1
    asl glyph
    rol glyph+1
    asl glyph
    rol glyph+1
    lda glyph+1
    clc
    adc #>LETTERBUF
    sta glyph+1
    jsr cell_at
    ldy #7
@byte:
    lda (glyph),y
    sta (bp),y
    dey
    bpl @byte
    ldy #0
    lda ink
    sta (cp),y
    inc col
    rts

; The words at AY, ended by nought.
print:
    sta text
    sty text+1
    lda #0
    sta at
@next:
    ldy at
    lda (text),y
    beq @done
    jsr letter
    inc at
    bne @next
@done:
    rts

; Words AY in the middle-left of row X, light on black.
message:
    stx row
    pha
    lda #6
    sta col
    lda #I_LIT * 16
    sta ink
    pla
    jmp print

word_on:  .byte "ON ", 0
word_off: .byte "OFF", 0
sure:     .byte " END THE GAME?  FIRE: YES ", 0

; ---- what is pressed -------------------------------------------------------------

; Waits for the next 50th. ev: what has been pushed or pressed since the last: 1 up, 2 down, 4 left, 8 right,
; 16 choose, 32 back.
events:
    lda frames
@wait:
    cmp frames
    beq @wait
    lda $dc00
    eor #$ff
    and #$1f            ; the joystick in port 2
    sta now_
    bne @mouse          ; its lines are the keyboard's too
    jsr scan_keys
    lda pressed+0
    and #$02            ; Return
    bne @ok
    lda pressed+7
    and #$10            ; space
    beq :+
@ok:
    lda now_
    ora #16
    sta now_
:   lda pressed+7
    and #$80            ; Run/Stop
    beq :+
    lda now_
    ora #32
    sta now_
:   lda pressed+1
    and #$80            ; either shift turns the cursor keys about
    sta f_factor
    lda pressed+6
    and #$10
    ora f_factor
    sta f_factor
    lda pressed+0
    and #$80            ; cursor down
    beq @across
    lda #2
    ldx f_factor
    beq :+
    lda #1
:   ora now_
    sta now_
@across:
    lda pressed+0
    and #$04            ; cursor right
    beq @mouse
    lda #8
    ldx f_factor
    beq :+
    lda #4
:   ora now_
    sta now_
@mouse:
    lda buttons         ; read in the interrupt
    and #$10
    beq :+
    lda now_
    ora #16
    sta now_
:   lda buttons
    and #1
    beq :+
    lda now_
    ora #32
    sta now_
:   ; the mouse moved far enough counts as a push
    lda mouse_dy+1
    bmi @down
    bne @up
    lda mouse_dy
    cmp #12
    bcc @moved
@up:
    lda now_
    ora #1
    sta now_
    jsr input_still
    jmp @moved
@down:
    cmp #$ff
    bne :+
    lda mouse_dy
    cmp #<(-11)
    bcs @moved
:   lda now_
    ora #2
    sta now_
    jsr input_still
@moved:
    lda before
    eor #$ff
    and now_
    sta ev
    lda now_
    sta before
    rts

; pressed: the eight columns of the keyboard, a set bit is a key held.
scan_keys:
    sei
    lda #$ff
    sta $dc02
    ldx #7
    lda #$7f
@column:
    sta $dc00
    pha
    lda $dc01
    eor #$ff
    sta pressed,x
    pla
    sec
    ror
    dex
    bpl @column
    lda #$c0
    sta $dc02
    lda #POT1
    sta $dc00
    cli
    rts

; ---- the floor's statistics --------------------------------------------------------

; The floor is left for going_to.
tally:
    lda going_to
    jsr episode_of
    sta episode
    lda floor
    jsr episode_of
    cmp episode
    beq :+
    jmp victory
:   lda #SONG_TALLY
    jsr play_song
    lda #0
    sta bonus
    sta bonus+1
    sta skipped
    lda floor_number
    cmp #10
    bne @usual
    ldx #S_SECRET
    jsr show
    lda #$99
    jsr add_score       ; 15,000
    lda #$51
    jsr add_score
    jsr any_key
    jmp on_to
@usual:
    ldx #S_TALLY
    jsr show
    lda #<BIGDIGITS_AT
    ldy #>BIGDIGITS_AT
    ldx #BIGDIGITS_BANK
    jsr to_patches

    ; the floor, the time and the par
    lda floor_number
    ldx #0
    jsr binary
    lda #30
    ldx #2
    jsr big_number
    lda play_secs
    ldx play_secs+1
    ldy #10
    jsr clock
    lda lv_par
    ora lv_par+1
    beq @nopar
    lda lv_par
    ldx lv_par+1
    ldy #12
    jsr clock
@nopar:
    ; a bonus of 500 for each second under par
    sec
    lda lv_par
    sbc play_secs
    sta f_left
    lda lv_par+1
    sbc play_secs+1
    sta f_left+1
    bcc @ratios
@second:
    lda f_left
    ora f_left+1
    beq @ratios
    lda #5
    jsr add_bonus
    lda f_left
    bne :+
    dec f_left+1
:   dec f_left
    jmp @second
@ratios:
    jsr show_bonus
    ; the killed
    lda actors
    sta whole
    ldx #0
    ldy #0
@dead:
    cpx actors
    beq @counted
    lda actor_state,x
    cmp #STATE_DYING
    bcc @lives
    cmp #STATE_FLY      ; thrown things and ghosts are not counted
    bcc @killed
    dec whole
    bcs @lives
@killed:
    iny
@lives:
    inx
    bne @dead
@counted:
    sty f_part
    lda #15
    jsr ratio
    ; the secret walls pushed
    ldx #0
    ldy #0
@wall:
    cpx lv_secrets
    beq @walls
    lda pushed,x
    beq :+
    iny
:   inx
    bne @wall
@walls:
    sty f_part
    lda lv_secrets
    sta whole
    lda #17
    jsr ratio
    lda got_treasure
    sta f_part
    lda lv_treasures
    sta whole
    lda #19
    jsr ratio
    jsr any_key
on_to:
    lda going_to
    sec
    rts

; A: the floor, A: its episode.
episode_of:
    ldx #$ff
    sec
@ten:
    inx
    sbc #10
    bcs @ten
    txa
    rts

; 10,000 for all of them, after the number has counted up, at row A.
ratio:
    sta ratio_row
    ; part * 100 / whole
    lda #0
    sta percent
    sta f_left
    sta f_left+1
    ldx f_part
    beq @known
@hundred:
    lda f_left
    clc
    adc #100
    sta f_left
    bcc :+
    inc f_left+1
:   dex
    bne @hundred
    lda whole
    beq @known
@divide:
    lda f_left
    sec
    sbc whole
    tax
    lda f_left+1
    sbc #0
    bcc @known
    sta f_left+1
    stx f_left
    inc percent
    lda percent
    cmp #100
    bcc @divide
@known:
    lda #0
    sta counted
@count:
    jsr show_percent
    lda counted
    cmp percent
    beq @there
    lda skipped
    bne @jump
    jsr events
    lda ev
    and #16 + 32
    beq :+
    inc skipped
@jump:
    lda percent
    sta counted
    jmp @count
:   lda counted
    clc
    adc #2
    cmp percent
    bcc :+
    lda percent
:   sta counted
    and #15
    bne @count
    lda #SND_ENDBONUS1
    jsr play_sfx
    jmp @count
@there:
    ldx #SND_NOBONUS
    lda percent
    beq @sound
    ldx #SND_ENDBONUS2
    cmp #100
    bne @sound
    lda #$99            ; 10,000
    jsr add_bonus
    lda #$01
    jsr add_bonus
    jsr show_bonus
    ldx #SND_PERCENT
@sound:
    txa
    jsr play_sfx
    ; a moment before the next
    ldx #20
@rest:
    lda skipped
    bne @done
    stx wait_left
    jsr events
    ldx wait_left
    lda ev
    and #16 + 32
    beq :+
    inc skipped
:   dex
    bne @rest
@done:
    rts

show_percent:
    lda ratio_row
    sta row
    lda #36
    sta col
    lda #11             ; the percent sign
    jsr big_digit
    lda counted
    ldx #0
    jsr binary
    lda #36
    ldx ratio_row
    jmp big_number

; A hundreds, in decimal, onto the score and the bonus shown.
add_bonus:
    pha
    jsr add_score
    pla
    sed
    clc
    adc bonus
    sta bonus
    lda bonus+1
    adc #0
    sta bonus+1
    cld
    rts

; The bonus, ending before column 38 of row 7: its hundreds and two noughts.
show_bonus:
    lda #0
    sta number
    lda bonus
    sta number+1
    lda bonus+1
    sta number+2
    lda #38
    ldx #7
    jmp big_number

; A and X: seconds. Minutes and seconds in row Y, ending before column 36.
clock:
    sty clock_row
    sta f_left
    stx f_left+1
    ldy #0
@minute:
    lda f_left
    sec
    sbc #60
    tax
    lda f_left+1
    sbc #0
    bcc @seconds
    sta f_left+1
    stx f_left
    iny
    bne @minute
@seconds:
    sty minutes
    lda clock_row
    sta row
    ; the seconds as two digits, whatever they are
    lda f_left
    ldx #0
    jsr binary
    lda number
    pha
    and #15
    tax
    lda #34
    sta col
    txa
    jsr big_digit
    lda clock_row
    sta row
    lda #32
    sta col
    pla
    lsr
    lsr
    lsr
    lsr
    jsr big_digit
    lda clock_row
    sta row
    lda #30
    sta col
    lda #10             ; the colon
    jsr big_digit
    lda minutes
    ldx #0
    jsr binary
    lda #30
    ldx clock_row
    jmp big_number

; A and X: a number, to three bytes of decimal digits in number, the lowest first.
binary:
    sta f_left
    stx f_left+1
    lda #0
    sta number
    sta number+1
    sta number+2
    ldx #16
    sed
@bit:
    asl f_left
    rol f_left+1
    lda number
    adc number
    sta number
    lda number+1
    adc number+1
    sta number+1
    lda number+2
    adc number+2
    sta number+2
    dex
    bne @bit
    cld
    rts

; number, without leading noughts, in big digits ending before column A of row X.
big_number:
    sta end_col
    stx number_row
    lda #5
    sta place
@skip:
    jsr digit_of
    bne @draw
    dec place
    bne @skip
@draw:
    ; place + 1 digits, two cells each
    lda place
    clc
    adc #1
    asl
    sta f_factor
    lda end_col
    sec
    sbc f_factor
    sta digit_col_
@next:
    jsr digit_of
    pha
    lda number_row
    sta row
    lda digit_col_
    sta col
    pla
    jsr big_digit
    lda digit_col_
    clc
    adc #2
    sta digit_col_
    dec place
    bpl @next
    rts

; A: the digit at place (0 the lowest) of number; the flags follow it.
digit_of:
    lda place
    lsr
    tax
    lda number,x
    bcc :+
    lsr
    lsr
    lsr
    lsr
:   and #15
    rts

; The big digit A (10 the colon, 11 percent) at col, row.
big_digit:
    ldy #36
    jsr times16
    lda #2
    sta wide
    sta high
    jmp draw_patch

; ---- an episode won -------------------------------------------------------------

victory:
    lda #SONG_VICTORY
    jsr play_song
    ldx #S_VICTORY
    jsr show
    lda #<BIGDIGITS_AT
    ldy #>BIGDIGITS_AT
    ldx #BIGDIGITS_BANK
    jsr to_patches
    ldx #2
@score:
    lda score,x
    sta number,x
    dex
    bpl @score
    lda #30
    ldx #10
    jsr big_number
    lda floor
    jsr episode_of
    asl
    tax
    lda names,x
    ldy names+1,x
    pha
    lda #16
    sta row
    lda #14
    sta col
    lda #I_HEAD * 16 + 11
    sta ink
    pla
    jsr print
    jsr any_key
    jsr song_scores
    jsr new_score
    jmp title

names: .word name0, name1, name2, name3, name4, name5
name0: .byte "ESCAPE FROM WOLFENSTEIN", 0
name1: .byte "OPERATION: EISENFAUST", 0
name2: .byte "DIE, FUHRER, DIE!", 0
name3: .byte "A DARK SECRET", 0
name4: .byte "TRAIL OF THE MADMAN", 0
name5: .byte "CONFRONTATION", 0

; ---- high scores ----------------------------------------------------------------

; The player's score into the table if it is high enough, with a name; then the table.
new_score:
    ldx #0              ; along the table
    stx item
@compare:
    lda score+2
    cmp table+NAME+2,x
    bne @differ
    lda score+1
    cmp table+NAME+1,x
    bne @differ
    lda score
    cmp table+NAME,x
@differ:
    beq @lower          ; an equal score stays below
    bcs @here
@lower:
    txa
    clc
    adc #ENTRY
    tax
    inc item
    lda item
    cmp #SCORES
    bne @compare
    jsr show_scores
    jmp any_key
@here:
    stx newat           ; where the new one goes; those below move down
    ldx #SCORES * ENTRY - ENTRY - 1
@move:
    cpx newat
    bcc @moved
    lda table,x
    sta table+ENTRY,x
    cpx #0
    beq @moved
    dex
    jmp @move
@moved:
    ldx newat
    ldy #NAME
    lda #' '
@clear:
    sta table,x
    inx
    dey
    bne @clear
    lda score
    sta table,x
    lda score+1
    sta table+1,x
    lda score+2
    sta table+2,x
    lda floor
    sta table+3,x
    jsr show_scores
    jsr type_name
    jmp save_scores

show_scores:
    ldx #S_SCORES
    jsr show
    lda #0
    sta line
    sta entry
@line:
    jsr draw_entry
    lda entry
    clc
    adc #ENTRY
    sta entry
    inc line
    lda line
    cmp #SCORES
    bne @line
    rts

; Line `line` of the table, whose entry begins at `entry`.
draw_entry:
    lda line
    asl
    clc
    adc #10
    sta row
    lda #3
    sta col
    lda #I_LIT * 16 + 2
    sta ink
    lda #0
    sta at
@name:
    lda entry
    clc
    adc at
    tax
    lda table,x
    jsr letter
    inc at
    lda at
    cmp #NAME
    bne @name
    ; the score: six digits
    lda #29
    sta col
    ldx entry
    lda table+NAME,x
    sta number
    lda table+NAME+1,x
    sta number+1
    lda table+NAME+2,x
    sta number+2
    lda #5
    sta place
    lda #0
    sta leading
@digit:
    jsr digit_of
    bne @shown
    ldx leading
    bne @shown
    ldx place
    beq @shown
    lda #' '
    bne @put
@shown:
    inc leading
    ora #'0'
@put:
    jsr letter
    dec place
    bpl @digit
    ; episode and floor
    lda #20
    sta col
    ldx entry
    lda table+NAME+3,x
    ; fall into print_floor

; Floor A as "E1/L3" at col, row.
print_floor:
    sta floor_shown
    jsr episode_of
    pha
    lda #'E'
    jsr letter
    pla
    clc
    adc #'1'
    jsr letter
    lda #'/'
    jsr letter
    lda #'L'
    jsr letter
    lda floor_shown
@floor:
    cmp #10
    bcc :+
    sbc #10
    bcs @floor
:   clc
    adc #'1'
    cmp #'9' + 1
    bcc :+
    lda #'1'
    jsr letter
    lda #'0'
:   jmp letter

; The name of the line just put in: from the keyboard, or with the joystick up and down through the letters, right for
; the next and fire when done.
type_name:
    lda item
    sta line
    lda newat
    sta entry
    lda #0
    sta typed
    sta heldkey
    lda #'A'
    sta current
@again:
    jsr put_current
@wait:
    jsr events
    lda ev
    and #1
    beq :+
    inc current
    lda current
    cmp #'Z' + 1
    bcc @again
    lda #'A'
    sta current
    bne @again
:   lda ev
    and #2
    beq :+
    dec current
    lda current
    cmp #'A'
    bcs @again
    lda #'Z'
    sta current
    bne @again
:   lda ev
    and #8
    beq :+
    jsr accept
    jmp @again
:   ; a letter on the keyboard, or delete
    lda now_
    and #$1f
    bne @buttons
    jsr typed_key
    beq @buttons
    cmp #1
    bne @char
    lda typed
    beq @wait
    jsr put_blank
    dec typed
    jmp @again
@char:
    sta current
    jsr put_current
    jsr accept
    jmp @again
@buttons:
    lda ev
    and #16
    beq @wait
    ; done: what is being chosen counts too if nothing is there yet
    lda typed
    bne :+
    jsr put_current
    inc typed
:   jsr put_blank
    lda #SND_SELECT
    jmp play_sfx

; x: where the letter being typed goes in the table.
slot:
    lda entry
    clc
    adc typed
    tax
    rts

put_current:
    lda typed
    cmp #NAME
    bcs @full
    jsr slot
    lda current
    sta table,x
    jsr draw_entry
@full:
    rts

put_blank:
    lda typed
    cmp #NAME
    bcs @full
    jsr slot
    lda #' '
    sta table,x
    jsr draw_entry
@full:
    rts

accept:
    lda typed
    cmp #NAME
    bcs @full
    inc typed
    lda #'A'
    sta current
@full:
    rts

; A: the letter or digit newly pressed, 1 for delete, 0 for none.
typed_key:
    jsr scan_keys
    ldx #0
@key:
    lda keycodes,x
    beq @none
    lda key_column,x
    tay
    lda pressed,y
    and key_bit,x
    bne @found
    inx
    bne @key
@none:
    lda #0
    sta heldkey
    rts
@found:
    lda keycodes,x
    cmp heldkey
    beq @held
    sta heldkey
    rts
@held:
    lda #0
    rts

; the letters, the digits and delete by their places: column (port A) and row (port B)
keycodes:   .byte 'A','B','C','D','E','F','G','H','I','J','K','L','M','N','O','P','Q','R','S','T','U','V','W','X','Y','Z','0','1','2','3','4','5','6','7','8','9', 1, 0
key_column: .byte 1,3,2,2,1,2,3,3,4,4,4,5,4,4,4,5,7,2,1,2,3,3,1,2,3,1,4,7,7,1,1,2,2,3,3,4,0
key_bit:    .byte $04,$10,$10,$04,$40,$20,$04,$20,$02,$04,$20,$04,$10,$80,$40,$02,$40,$02,$20,$40,$40,$80,$02,$80,$02,$10,$08,$01,$08,$01,$08,$01,$08,$01,$08,$01,$01

empty_entry: .byte "BEVYWOLF", $00, $00, $01, 0

playing:    .byte 0     ; a game is there to go back to
episode:    .byte 0
pick:       .byte 0
which:      .byte 0
which_screen: .byte 0
item:       .byte 0
enabled:    .res 8
count_rows: .byte 0
row:        .byte 0
col:        .byte 0
col_from:   .byte 0
wide:       .byte 0
high:       .byte 0
across:     .byte 0
ink:        .byte 0
at:         .byte 0
f_factor:     .byte 0, 0
now_:       .byte 0
before:     .byte 0
ev:         .byte 0
pressed:    .res 8
bonus:      .byte 0, 0
skipped:    .byte 0
f_left:     .byte 0, 0
f_part:     .byte 0
whole:      .byte 0
percent:    .byte 0
counted:    .byte 0
ratio_row:  .byte 0
wait_left:  .byte 0
clock_row:  .byte 0
minutes:    .byte 0
number:     .byte 0, 0, 0
number_row: .byte 0
end_col:    .byte 0
digit_col_: .byte 0
place:      .byte 0
entry:      .byte 0
line:       .byte 0
leading:    .byte 0
typed:      .byte 0
current:    .byte 0
heldkey:    .byte 0
newat:      .byte 0
floor_shown: .byte 0
.include "disk.s"

.assert * <= LETTERBUF, lderror, "the front end has grown into its buffers"
.code
