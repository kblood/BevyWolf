/* The display: 320 by 200 in 256 colours (8 bitplanes, fetched 64 bits at a time). In the game the copper shows each
 * of the 80 rows of the view twice and then the 40 lines of the status bar, which follow in the same buffer; three
 * buffers take turns. Menus use one buffer of 200 lines. The palette is at the head of each copper list. */
#include "game.h"

void start_interrupts(void);

u8 *chunky, *full;
static u8 *views[3];
static volatile u8 shown, ready = 0xff;
static volatile u8 in_game;
static u16 *lists[2];                   /* the game's and the menus' */
static u16 *planes_at[2], *palette_at[2];
static u8 base_palette[768];
static int tint_red, tint_gold, level = 16;
static void *old_view;

#define LINE(y) (0x34 + (y))

static u16 *move(u16 *c, u16 reg, u16 value)
{
    *c++ = reg;
    *c++ = value;
    return c;
}

static u16 *wait(u16 *c, u16 line)
{
    *c++ = (line & 0xff) << 8 | 0x07;
    *c++ = 0xfffe;
    return c;
}

/* 8 banks of 32 colours, each written as the high and then the low halves of red, green and blue. */
static void fill_palette(u16 *c)
{
    int bank, i;
    for (bank = 0; bank < 8; bank++) {
        u16 *high = c + 1, *low = c + 1 + 33 * 2;
        const u8 *p = base_palette + bank * 96;
        for (i = 0; i < 32; i++, p += 3) {
            int r = p[0], g = p[1], b = p[2];
            if (tint_red) {
                r += ((255 - r) * tint_red) >> 3;
                g -= (g * tint_red) >> 3;
                b -= (b * tint_red) >> 3;
            } else if (tint_gold) {
                r += ((255 - r) * tint_gold) >> 4;
                g += ((230 - g) * tint_gold) >> 4;
                b -= (b * tint_gold) >> 4;
            }
            if (level != 16) {
                r = r * level >> 4;
                g = g * level >> 4;
                b = b * level >> 4;
            }
            high[2 + 2 * i] = (r & 0xf0) << 4 | (g & 0xf0) | b >> 4;
            low[2 + 2 * i] = (r & 0x0f) << 8 | (g & 0x0f) << 4 | (b & 0x0f);
        }
        c += 2 * 66;
    }
}

static u16 *build(u16 *c, int game)
{
    int bank, i;
    c = move(c, 0x1fc, 0x0003);         /* 64-bit fetches for the planes */
    c = move(c, 0x096, 0x0020);         /* no sprites */
    c = move(c, 0x08e, 0x3481);
    c = move(c, 0x090, 0xfcc1);
    c = move(c, 0x092, 0x0038);
    c = move(c, 0x094, 0x00b8);
    c = move(c, 0x100, 0x0201);
    c = move(c, 0x102, 0x0000);
    c = move(c, 0x104, 0x0224);
    c = move(c, 0x10c, 0x0011);
    c = move(c, 0x108, 280);
    c = move(c, 0x10a, 280);
    palette_at[!game] = c;
    for (bank = 0; bank < 8; bank++) {
        c = move(c, 0x106, bank << 13 | 0x0c00);
        for (i = 0; i < 32; i++)
            c = move(c, 0x180 + 2 * i, 0);
        c = move(c, 0x106, bank << 13 | 0x0e00);
        for (i = 0; i < 32; i++)
            c = move(c, 0x180 + 2 * i, 0);
    }
    c = move(c, 0x106, 0x0c00);
    /* the planes' places come late, so that the vertical blank server has written them by then */
    c = wait(c, 0x2c);
    planes_at[!game] = c;
    for (i = 0; i < 8; i++) {
        c = move(c, 0x0e0 + 4 * i, 0);
        c = move(c, 0x0e2 + 4 * i, 0);
    }
    c = wait(c, LINE(0));
    c = move(c, 0x100, 0x0211);         /* 8 planes */
    if (game) {
        for (i = 0; i < 160; i++) {
            c = wait(c, LINE(i));
            c = move(c, 0x108, i & 1 ? 280 : -40);
            c = move(c, 0x10a, i & 1 ? 280 : -40);
        }
        c = wait(c, LINE(160));
        c = move(c, 0x108, 280);
        c = move(c, 0x10a, 280);
    }
    c = wait(c, LINE(200));
    c = move(c, 0x100, 0x0201);
    *c++ = 0xffff;
    *c++ = 0xfffe;
    return c;
}

static void point(int which, const u8 *buffer)
{
    u16 *c = planes_at[which];
    int i;
    for (i = 0; i < 8; i++, c += 4) {
        u32 p = (u32)buffer + 40 * i;
        c[1] = p >> 16;
        c[3] = p;
    }
}

void video_vblank(void)
{
    if (!lists[0])
        return;
    if (in_game) {
        if (ready != 0xff) {
            shown = ready;
            ready = 0xff;
        }
        point(0, views[shown]);
        COP1LC = (u32)lists[0];
    } else {
        point(1, full);
        COP1LC = (u32)lists[1];
    }
}

void video_open(const u8 *palette)
{
    int i;
    memcpy(base_palette, palette, 768);
    for (i = 0; i < 3; i++)
        views[i] = memory(VIEW_BYTES + BAR_BYTES, MEMF_CHIP);
    full = memory(FULL_BYTES, MEMF_CHIP);
    chunky = memory(COLUMNS * ROWS, MEMF_ANY);
    lists[0] = memory(8192, MEMF_CHIP);
    lists[1] = memory(4096, MEMF_CHIP);
    build(lists[0], 1);
    build(lists[1], 0);
    fill_palette(palette_at[0]);
    fill_palette(palette_at[1]);
    point(0, views[0]);
    point(1, full);
    old_view = *(void **)((u8 *)GfxBase + 34);
    LoadView(0);
    WaitTOF();
    WaitTOF();
    start_interrupts();
    COP1LC = (u32)lists[1];
    COPJMP1 = 0;
    DMACON = 0x8380;
}

void video_close(void)
{
    if (!lists[0])
        return;
    lists[0] = 0;
    DMACON = 0x0100;
    FMODE = 0;
    CUSTOM(0x10c) = 0x0011;
    CUSTOM(0x106) = 0x0c00;
    LoadView(old_view);
    COP1LC = *(u32 *)((u8 *)GfxBase + 38);
    COPJMP1 = 0;
    WaitTOF();
    WaitTOF();
    DMACON = 0x83e0;
}

static void repaint(void)
{
    fill_palette(palette_at[0]);
    fill_palette(palette_at[1]);
}

void tint(int red, int gold)
{
    if (red > 4)
        red = 4;
    if (gold > 4)
        gold = 4;
    if (red == tint_red && gold == tint_gold)
        return;
    tint_red = red;
    tint_gold = gold;
    fill_palette(palette_at[0]);
}

void brightness(int to)
{
    if (to != level) {
        level = to;
        repaint();
    }
}

void show_full(void)
{
    tint_red = tint_gold = 0;
    repaint();
    in_game = 0;
}

void show_game(void)
{
    ready = 0xff;
    in_game = 1;
}

u8 *next_view(void)
{
    int i = 0;
    while (i == shown || i == ready)
        i++;
    return views[i];
}

void ready_view(const u8 *view)
{
    ready = view == views[0] ? 0 : view == views[1] ? 1 : 2;
}

/* ---- planar drawing ------------------------------------------------------------------------------------------------ */
void paste_bar(const u8 *from, int width_bytes, int rows, int x_byte, int y)
{
    int v, r, p, b;
    for (v = 0; v < 3; v++) {
        u8 *to = views[v] + VIEW_BYTES + y * ROW_BYTES + x_byte;
        const u8 *f = from;
        for (r = 0; r < rows; r++, to += ROW_BYTES)
            for (p = 0; p < 8; p++)
                for (b = 0; b < width_bytes; b++)
                    to[p * 40 + b] = *f++;
    }
}

void set_bar(const u8 *bar)
{
    int v;
    for (v = 0; v < 3; v++)
        memcpy(views[v] + VIEW_BYTES, bar, BAR_BYTES);
}

void full_rect(int x, int y, int width, int height, u8 colour)
{
    int row, p;
    int first = x >> 3, last = (x + width - 1) >> 3;
    u8 left = 0xff >> (x & 7), right = 0xff << (7 - ((x + width - 1) & 7));
    if (width <= 0 || height <= 0)
        return;
    for (row = y; row < y + height; row++)
        for (p = 0; p < 8; p++) {
            u8 *to = full + row * ROW_BYTES + p * 40;
            u8 on = colour >> p & 1 ? 0xff : 0;
            int b;
            for (b = first; b <= last; b++) {
                u8 mask = 0xff;
                if (b == first)
                    mask &= left;
                if (b == last)
                    mask &= right;
                to[b] = (to[b] & ~mask) | (on & mask);
            }
        }
}

void full_clear(u8 colour)
{
    int row, p;
    for (row = 0; row < 200; row++)
        for (p = 0; p < 8; p++)
            memset(full + row * ROW_BYTES + p * 40, colour >> p & 1 ? 0xff : 0, 40);
}

/* A planar picture at a byte's place (x a multiple of 8). */
void full_picture(const u8 *planes, int x, int y, int width, int height)
{
    int row, p, bytes = width / 8;
    for (row = 0; row < height; row++)
        for (p = 0; p < 8; p++, planes += bytes)
            memcpy(full + (y + row) * ROW_BYTES + p * 40 + x / 8, planes, bytes);
}

/* The same, leaving out one colour. */
void full_masked(const u8 *planes, int x, int y, int width, int height, u8 clear)
{
    int row, p, b, bytes = width / 8;
    for (row = 0; row < height; row++, planes += bytes * 8)
        for (b = 0; b < bytes; b++) {
            u8 same = 0xff;
            for (p = 0; p < 8; p++)
                same &= clear >> p & 1 ? planes[p * bytes + b] : ~planes[p * bytes + b];
            for (p = 0; p < 8; p++) {
                u8 *to = full + (y + row) * ROW_BYTES + p * 40 + x / 8 + b;
                *to = (*to & same) | (planes[p * bytes + b] & ~same);
            }
        }
}

/* ---- text ----------------------------------------------------------------------------------------------------------- */
extern const u8 *font;

static const u8 *glyph(char ch)
{
    u8 code = ch < 32 || ch > 126 ? '?' : ch;
    return font + 2 + (code - 32) * (2 + 2 * FONT_HEIGHT);
}

int text_width(const char *text)
{
    int w = 0;
    while (*text)
        w += be16(glyph(*text++));
    return w;
}

/* A letter's row is at most 16 dots: three bytes of each plane hold it wherever it begins. */
int full_text(int x, int y, const char *text, u8 colour)
{
    for (; *text; text++) {
        const u8 *g = glyph(*text);
        int width = be16(g), row, p, b;
        if (x >= 0 && x + width <= 320)
            for (row = 0; row < FONT_HEIGHT; row++) {
                u32 bits = (u32)be16(g + 2 + 2 * row) << 8 >> (x & 7);
                u8 *to = full + (y + row) * ROW_BYTES + (x >> 3);
                if (!bits)
                    continue;
                for (p = 0; p < 8; p++, to += 40)
                    for (b = 0; b < 3; b++) {
                        u8 mask = bits >> (16 - 8 * b);
                        if (colour >> p & 1)
                            to[b] |= mask;
                        else
                            to[b] &= ~mask;
                    }
            }
        x += width;
    }
    return x;
}
