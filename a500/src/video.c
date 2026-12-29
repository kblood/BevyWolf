/* The display: 320 by 200 in 16 colours (4 interleaved bitplanes). In the game the copper shows each of the 72 rows of
 * the view twice, gives ceiling and floor their colour, and shows the status bar below; three views take turns. The
 * weapon is four pairs of attached hardware sprites. Menus use one screen in the memory of the three views. */
#include "game.h"

u8 *full;
static u8 *views[3], *bar, *no_sprite;
static volatile u8 shown, ready = 0xff;
static volatile u8 in_game;
static u16 *lists[2];                   /* the game's and the menus' */
static u16 *view_planes, *sprites_at[2], *gun_palette, *menu_palette;
static const u8 *gun;
static u16 gun_bytes;
static const u16 *bar_colours;
static void *old_view;
static u8 blitter_ours;

#define LINE(y) (0x34 + (y))

static u16 *move(u16 *c, u16 reg, u16 value)
{
    *c++ = reg;
    *c++ = value;
    return c;
}

/* a place on a line (colour clocks) */
static u16 *wait_at(u16 *c, u16 line, u8 across)
{
    *c++ = (line & 0xff) << 8 | across | 1;
    *c++ = 0xfffe;
    return c;
}

static u16 *wait(u16 *c, u16 line) { return wait_at(c, line, 0x06); }

static u16 *put_long(u16 *c, u16 reg, u32 value)
{
    c = move(c, reg, value >> 16);
    return move(c, reg + 2, value);
}

static u16 *begin(u16 *c, int which, u16 modulo)
{
    int i;
    c = move(c, 0x08e, 0x3481);         /* the window: 320 by 200 */
    c = move(c, 0x090, 0xfcc1);
    c = move(c, 0x092, 0x0038);
    c = move(c, 0x094, 0x00d0);
    c = move(c, 0x100, 0x0200);
    c = move(c, 0x102, 0x0000);
    c = move(c, 0x104, 0x0024);         /* sprites before the playfield */
    c = move(c, 0x108, modulo);
    c = move(c, 0x10a, modulo);
    /* places come late, so that the vertical blank server has written them by then */
    c = wait(c, 0x14);
    sprites_at[which] = c;
    for (i = 0; i < 8; i++)
        c = put_long(c, 0x120 + 4 * i, (u32)no_sprite);
    return c;
}

/* The game's list. Everything but the words for planes, sprites and the weapon's colours stays as it is on a floor. */
void video_look(const u16 *look)
{
    u16 *c = lists[0];
    int i;
    c = move(c, 0x180, look[15]);
    c = begin(c, 0, 120);
    for (i = 1; i < 16; i++)
        c = move(c, 0x180 + 2 * i, look[i]);
    gun_palette = c;
    for (i = 0; i < 15; i++)
        c = move(c, 0x1a2 + 2 * i, 0);
    c = wait(c, 0x2c);
    view_planes = c;
    for (i = 0; i < 4; i++)
        c = put_long(c, 0x0e0 + 4 * i, (u32)views[0] + 40 * i);
    for (i = 0; i < 2 * ROWS; i++) {
        /* A row is shown twice: back after the first line, on after the second. Ceiling and floor are the
           background colour, only across the view: the frame's colour comes back to its right. */
        c = wait(c, LINE(8 + i));
        if (i == 0)
            c = move(c, 0x100, 0x4200);
        c = move(c, 0x108, i & 1 ? 120 : -40);
        c = move(c, 0x10a, i & 1 ? 120 : -40);
        c = wait_at(c, LINE(8 + i), 0x44);
        c = move(c, 0x180, look[i < ROWS ? 16 : 17]);
        c = wait_at(c, LINE(8 + i), 0xd6);
        c = move(c, 0x180, look[15]);
    }
    c = wait(c, LINE(152));
    c = move(c, 0x100, 0x0200);
    c = move(c, 0x180, look[15]);
    for (i = 1; i < 16; i++)
        c = move(c, 0x180 + 2 * i, bar_colours[i]);
    for (i = 0; i < 4; i++)
        c = put_long(c, 0x0e0 + 4 * i, (u32)bar + 40 * i);
    c = wait(c, LINE(160));
    c = move(c, 0x180, bar_colours[0]);
    c = move(c, 0x100, 0x4200);
    c = wait(c, LINE(200));
    c = move(c, 0x100, 0x0200);
    c = move(c, 0x180, 0);
    *c++ = 0xffff;
    *c++ = 0xfffe;
}

static void build_menu_list(void)
{
    u16 *c = begin(lists[1], 1, 120);
    int i;
    menu_palette = c;
    for (i = 0; i < 16; i++)
        c = move(c, 0x180 + 2 * i, 0);
    c = wait(c, 0x2c);
    for (i = 0; i < 4; i++)
        c = put_long(c, 0x0e0 + 4 * i, (u32)full + 40 * i);
    c = wait(c, LINE(0));
    c = move(c, 0x100, 0x4200);
    c = wait(c, LINE(200));
    c = move(c, 0x100, 0x0200);
    *c++ = 0xffff;
    *c++ = 0xfffe;
}

void video_vblank(void)
{
    int i;
    u32 p;
    u16 *c;
    if (!lists[0])
        return;
    if (!in_game) {
        COP1LC = (u32)lists[1];
        return;
    }
    if (ready != 0xff) {
        shown = ready;
        ready = 0xff;
    }
    p = (u32)views[shown];
    for (i = 0, c = view_planes; i < 4; i++, c += 4, p += 40) {
        c[1] = p >> 16;
        c[3] = p;
    }
    p = gun ? (u32)gun : (u32)no_sprite;
    for (i = 0, c = sprites_at[0]; i < 8; i++, c += 4) {
        c[1] = p >> 16;
        c[3] = p;
        if (gun)
            p += gun_bytes;
    }
    COP1LC = (u32)lists[0];
}

void video_open(const u16 *bar_palette)
{
    int i;
    bar_colours = bar_palette;
    full = memory(3 * VIEW_BYTES, MEMF_CHIP);
    for (i = 0; i < 3; i++)
        views[i] = full + i * VIEW_BYTES;
    bar = memory(40 * ROW_BYTES, MEMF_CHIP);
    no_sprite = memory(16, MEMF_CHIP);
    lists[1] = memory(1024, MEMF_CHIP);
    build_menu_list();
    lists[0] = memory(6144, MEMF_CHIP);
    old_view = *(void **)((u8 *)GfxBase + 34);
    LoadView(0);
    WaitTOF();
    WaitTOF();
    start_interrupts();
    COP1LC = (u32)lists[1];
    COPJMP1 = 0;
    DMACON = 0x83e0;                    /* bitplanes, copper, blitter, sprites */
    POTGO = 0xff00;
}

static void gfx_call(int offset)
{
    register void *a6 __asm__("a6") = GfxBase;
    register void *a0 __asm__("a0") = (u8 *)GfxBase + offset;
    __asm__ volatile("jsr (%%a0)" : "+r"(a0) : "r"(a6) : "d0", "d1", "a1", "cc", "memory");
}

/* The system decodes floppy tracks and draws with the blitter: it is ours only while the game draws. */
static void own_blitter(int ours)
{
    if (ours == blitter_ours)
        return;
    blitter_ours = ours;
    blit_wait();
    gfx_call(ours ? -456 : -462);
}

void video_close(void)
{
    if (!lists[0])
        return;
    own_blitter(0);
    lists[0] = 0;
    LoadView(old_view);
    COP1LC = *(u32 *)((u8 *)GfxBase + 38);
    COPJMP1 = 0;
    WaitTOF();
    WaitTOF();
}

void video_gun(const u8 *sprites, u16 sprite_bytes)
{
    /* taken together by the vertical blank */
    if (sprites == gun)
        return;
    gun = 0;
    gun_bytes = sprite_bytes;
    gun = sprites;
}

void video_gun_colours(const u16 *colours)
{
    int i;
    for (i = 0; i < 15; i++)
        gun_palette[2 * i + 1] = colours[i];
}

void show_full(const u16 *palette)
{
    int i;
    for (i = 0; i < 16; i++)
        menu_palette[2 * i + 1] = palette[i];
}

/* The three views have a border of colour 15 left and right. */
void show_game(void)
{
    int i, b;
    u8 *row = full;
    for (i = 0; i < 3 * ROWS * 4; i++, row += 40)
        for (b = 0; b < 40; b++)
            row[b] = b < 4 || b >= 36 ? 0xff : 0;
    own_blitter(1);
    ready = 0xff;
    in_game = 1;
}

void border(u16 colour) { lists[0][1] = colour; }

u8 *next_view(void)
{
    int i = 0;
    while (i == shown || i == ready)
        i++;
    return views[i];
}

void ready_view(const u8 *view) { ready = view == views[0] ? 0 : view == views[1] ? 1 : 2; }

void blit_wait(void)
{
    (void)DMACONR;
    while (DMACONR & 0x4000)
        ;
}

void clear_view(u8 *view)
{
    blit_wait();
    BLTCON0 = 0x0100;
    BLTCON1 = 0;
    BLTDMOD = 8;
    BLTDPT = (u32)view + 4;
    BLTSIZE = (ROWS * 4) << 6 | 16;
}

/* ---- planar drawing ------------------------------------------------------------------------------------------------ */
void paste_bar(const u8 *from, int width_bytes, int rows, int x_byte, int y)
{
    u8 *to = bar + y * ROW_BYTES + x_byte;
    int r, p, b;
    for (r = 0; r < rows; r++, to += ROW_BYTES)
        for (p = 0; p < 4; p++)
            for (b = 0; b < width_bytes; b++)
                to[p * 40 + b] = *from++;
}

void set_bar(const u8 *planes) { memcpy(bar, planes, 40 * ROW_BYTES); }

/* From the game to an empty screen for menus. */
void full_clear(void)
{
    static const u16 dark[16];
    show_full(dark);
    in_game = 0;
    wait_frame();
    wait_frame();
    own_blitter(0);
    memset(full, 0, FULL_BYTES);
}

/* Empties a part; x and width are multiples of 8. */
void full_rect(int x, int y, int width, int height)
{
    int row, p;
    for (row = y; row < y + height; row++)
        for (p = 0; p < 4; p++)
            memset(full + row * ROW_BYTES + p * 40 + x / 8, 0, width / 8);
}

/* ---- text ----------------------------------------------------------------------------------------------------------- */
static const u8 *glyph(char ch)
{
    u8 code = ch < 32 || ch > 126 ? '?' : ch;
    return font + (code - 32) * (2 + 2 * FONT_HEIGHT);
}

int text_width(const char *text)
{
    int w = 0;
    while (*text)
        w += be16(glyph(*text++));
    return w;
}

/* A letter's row is at most 16 dots: three bytes of each plane hold it wherever it begins. The ground is empty. */
int full_text(int x, int y, const char *text, u8 colour)
{
    for (; *text; text++) {
        const u8 *g = glyph(*text);
        int width = be16(g), row, p, b;
        if (x >= 0 && x + width <= 320)
            for (row = 0; row < FONT_HEIGHT; row++) {
                u32 bits = (u32)be16(g + 2 + 2 * row) << 8 >> (x & 7);
                u8 *to = full + (y + row) * ROW_BYTES + (x >> 3);
                for (p = 0; p < 4; p++, to += 40)
                    if (colour >> p & 1)
                        for (b = 0; b < 3; b++)
                            to[b] |= bits >> (16 - 8 * b);
            }
        x += width;
    }
    return x;
}
