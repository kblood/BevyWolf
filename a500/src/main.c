/* BevyWolf on an Amiga 500: one floor, walked, with its doors, guards and dogs, the pistol and the status bar.
 *
 * The program takes the whole machine. It draws 64 columns of four dots and 72 rows of two lines straight into four
 * bitplanes; the copper doubles the lines and colours ceiling and floor, so only walls and things cost the
 * processor anything. The pistol is made of hardware sprites. Rules follow crates/wolf-core in whole numbers. */

#include "a500.h"

extern const u8 gamedata[];
#define DATA(name) ((const void *)(gamedata + D_##name))
#define CHIPDATA(name) ((const u8 *)(CHIPDATA_AT + C_##name))

/* ---- what the assembler reads ------------------------------------------------------------------------------- */
u8 map_ram[8192];               /* 4096 cells, then 4096 stamps of what has been seen */
u8 *mapmem;
u8 cast_stamp;
u16 cast_px, cast_pz, cast_angle;
const s16 *sine, *colangle;
const u16 *delta, *colcos;
const u8 *heightof, *walltex, *doorinfo, *doortex;
u16 openness[64];
u32 texbase[64];
u16 jamb_ew, jamb_ns;
u16 colh[COLUMNS];
const u8 *colptr[COLUMNS];
u16 zbuf[COLUMNS];
struct { void *move, *or_in; } scalers[HEIGHT_COUNT];
struct { u32 planes; u8 keep, pad[3]; } pairtab[256];

void cast_all(void);
void draw_walls(u8 *screen);
void plot_pair(u8 *screen, const u8 *left, const u8 *right, u32 rows, u32 v, u32 step);
void vbl_entry(void);
void ports_entry(void);
void unexpected(void);

/* GCC asks for these even without a library. */
void *memset(void *to, int value, unsigned long n)
{
    u8 *p = to;
    while (n--)
        *p++ = value;
    return to;
}

void *memcpy(void *to, const void *from, unsigned long n)
{
    u8 *p = to;
    const u8 *q = from;
    while (n--)
        *p++ = *q++;
    return to;
}

/* A quotient that fits a word, by the processor's own division. */
static inline u16 div16(u32 a, u16 b)
{
    __asm__("divu.w %1,%0" : "+d"(a) : "dmi"(b));
    return a;
}

static inline s32 mul(s16 a, s16 b)
{
    s32 r = a;
    __asm__("muls.w %1,%0" : "+d"(r) : "dmi"(b));
    return r;
}

static s16 sin_of(u16 a) { return sine[a & 2047]; }
static s16 cos_of(u16 a) { return sine[(a + 512) & 2047]; }

static u32 seed = 0x2a6d365b;
static u8 random_byte(void)
{
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed >> 11;
}

/* ---- interrupts, keys --------------------------------------------------------------------------------------- */
static volatile u32 frames;
static volatile u8 keys[128];
static volatile u8 pressed[128];
static volatile u8 last_key;

/* ---- the screen --------------------------------------------------------------------------------------------- */
#define LINE(y) (0x34 + (y))
static u16 *const copper = (u16 *)COPPER_AT;
static u16 *cop_planes, *cop_sprites, *cop_bar;
static u8 *const views[3] = { (u8 *)VIEW_AT, (u8 *)(VIEW_AT + VIEW_BYTES), (u8 *)(VIEW_AT + 2 * VIEW_BYTES) };
static volatile u8 shown, ready = 0xff;
static volatile u8 gun_frame;
static u8 gun_hidden;

static u16 *cop_move(u16 *c, u16 reg, u16 value)
{
    *c++ = reg;
    *c++ = value;
    return c;
}

static u16 *cop_wait(u16 *c, u16 line)
{
    *c++ = (line & 0xff) << 8 | 0x07;
    *c++ = 0xfffe;
    return c;
}

/* the same, at a place on the line (colour clocks) */
static u16 *cop_wait_at(u16 *c, u16 line, u8 across)
{
    *c++ = (line & 0xff) << 8 | across | 1;
    *c++ = 0xfffe;
    return c;
}

static u16 *cop_long(u16 *c, u16 reg, u32 value)
{
    c = cop_move(c, reg, value >> 16);
    return cop_move(c, reg + 2, value);
}

static void build_copper(void)
{
    const u16 *view = DATA(VIEWPAL), *bar = DATA(BARPAL), *gun = DATA(GUNPAL);
    u16 *c = copper;
    int i;
    c = cop_move(c, 0x08e, 0x3481);     /* the window: 320 by 200 */
    c = cop_move(c, 0x090, 0xfcc1);
    c = cop_move(c, 0x092, 0x0038);
    c = cop_move(c, 0x094, 0x00d0);
    c = cop_move(c, 0x100, 0x0200);
    c = cop_move(c, 0x102, 0x0000);
    c = cop_move(c, 0x104, 0x0024);     /* sprites before the playfield */
    c = cop_move(c, 0x108, 120);
    c = cop_move(c, 0x10a, 120);
    c = cop_move(c, 0x180, view[15]);
    for (i = 1; i < 16; i++)
        c = cop_move(c, 0x180 + 2 * i, view[i]);
    for (i = 0; i < 15; i++)
        c = cop_move(c, 0x1a2 + 2 * i, gun[i]);
    cop_sprites = c;
    for (i = 0; i < 8; i++)
        c = cop_long(c, 0x120 + 4 * i, NOSPRITE_AT);
    cop_planes = c;
    for (i = 0; i < 4; i++)
        c = cop_long(c, 0x0e0 + 4 * i, VIEW_AT + 40 * i);
    for (i = 0; i < 2 * ROWS; i++) {
        /* A row is shown twice: back after the first line, on after the second. Ceiling and floor are the
           background colour, only across the view: the frame's colour comes back to its right. */
        c = cop_wait(c, LINE(8 + i));
        if (i == 0)
            c = cop_move(c, 0x100, 0x4200);
        c = cop_move(c, 0x108, i & 1 ? 120 : -40);
        c = cop_move(c, 0x10a, i & 1 ? 120 : -40);
        c = cop_wait_at(c, LINE(8 + i), 0x44);
        c = cop_move(c, 0x180, i < ROWS ? CEILING_COLOUR : FLOOR_COLOUR);
        c = cop_wait_at(c, LINE(8 + i), 0xd6);
        c = cop_move(c, 0x180, view[15]);
    }
    c = cop_wait(c, LINE(152));
    c = cop_move(c, 0x100, 0x0200);
    c = cop_move(c, 0x180, view[15]);
    for (i = 1; i < 16; i++)
        c = cop_move(c, 0x180 + 2 * i, bar[i]);
    cop_bar = c;
    for (i = 0; i < 4; i++)
        c = cop_long(c, 0x0e0 + 4 * i, BAR_AT + 40 * i);
    c = cop_wait(c, LINE(160));
    c = cop_move(c, 0x180, bar[0]);
    c = cop_move(c, 0x100, 0x4200);
    c = cop_wait(c, LINE(200));
    c = cop_move(c, 0x100, 0x0200);
    c = cop_move(c, 0x180, 0);
    *c++ = 0xffff;
    *c++ = 0xfffe;
}

static void point_copper(void)
{
    u32 base = (u32)views[shown];
    int i;
    for (i = 0; i < 4; i++) {
        u32 p = base + 40 * i;
        cop_planes[4 * i + 1] = p >> 16;
        cop_planes[4 * i + 3] = p;
    }
    for (i = 0; i < 8; i++) {
        u32 p = gun_hidden ? NOSPRITE_AT : (u32)CHIPDATA(GUN) + (u32)(gun_frame * 8 + i) * GUN_SPRITE_BYTES;
        cop_sprites[4 * i + 1] = p >> 16;
        cop_sprites[4 * i + 3] = p;
    }
}

static u8 audio_started[2];

void vbl_handler(void)
{
    int i;
    INTREQ = 0x0020;
    frames++;
    if (ready != 0xff) {
        shown = ready;
        ready = 0xff;
    }
    point_copper();
    /* A sample that has just begun is followed by silence, so that it plays once. */
    for (i = 0; i < 2; i++)
        if (audio_started[i] && !--audio_started[i]) {
            REG32(AUD(i)) = SILENCE_AT;
            REG16(AUD(i) + 4) = 1;
        }
}

static void wait_lines(int lines)
{
    while (lines--) {
        u8 line = VPOSR >> 8;
        while ((u8)(VPOSR >> 8) == line)
            ;
    }
}

void ports_handler(void)
{
    u8 cause = CIAA_ICR;
    if (cause & 0x08) {
        u8 code = ~CIAA_SDR;
        code = code >> 1 | code << 7;
        CIAA_CRA |= 0x40;       /* acknowledge: pull the line for a while */
        wait_lines(3);
        CIAA_CRA &= ~0x40;
        keys[code & 0x7f] = !(code & 0x80);
        if (!(code & 0x80)) {
            pressed[code & 0x7f] = 1;
            last_key = code;
        }
    }
    INTREQ = 0x0008;
}

/* ---- sound --------------------------------------------------------------------------------------------------- */
enum { SND_PISTOL, SND_DOOR_OPEN, SND_DOOR_CLOSE, SND_HALT, SND_SCREAM, SND_ENEMY_SHOT, SND_HURT, SND_BARK, SND_DOG_DIES, SND_BITE };

static void play(int sound, int channel)
{
    const u32 *table = DATA(SOUNDTABLE);
    u32 at = table[2 * sound], length = table[2 * sound + 1];
    if (length < 4)
        return;
    DMACON = 1 << channel;
    wait_lines(2);
    REG32(AUD(channel)) = (u32)CHIPDATA(SOUNDS) + at;
    REG16(AUD(channel) + 4) = length / 2;
    REG16(AUD(channel) + 6) = SOUND_PERIOD;
    REG16(AUD(channel) + 8) = 64;
    DMACON = 0x8000 | 1 << channel;
    audio_started[channel] = 2;
}

/* ---- scalers ------------------------------------------------------------------------------------------------- */
static u16 *emit_rows(u16 *code, int height, int or_in)
{
    int top = (ROWS - height) / 2;
    int y = top > 0 ? top : 0;
    int end = top + height < ROWS ? top + height : ROWS;
    while (y < end) {
        int v = ((y - top) * 32 + 16) / height;
        int run = 1, p, r;
        if (v > 31)
            v = 31;
        while (y + run < end && ((y + run - top) * 32 + 16) / height == v)
            run++;
        if (or_in || run >= 3) {
            for (p = 0; p < 4; p++) {
                *code++ = 0x1029 | p << 9;              /* move.b d16(a1),dp */
                *code++ = v * 4 + p;
            }
            for (r = 0; r < run; r++)
                for (p = 0; p < 4; p++) {
                    *code++ = or_in ? 0x8128 | p << 9   /* or.b dp,d16(a0) */
                                    : 0x1140 | p;       /* move.b dp,d16(a0) */
                    *code++ = (y + r) * ROW_BYTES + p * 40;
                }
        } else {
            for (r = 0; r < run; r++)
                for (p = 0; p < 4; p++) {
                    *code++ = 0x1169;                   /* move.b d16(a1),d16(a0) */
                    *code++ = v * 4 + p;
                    *code++ = (y + r) * ROW_BYTES + p * 40;
                }
        }
        y += run;
    }
    *code++ = 0x4e75;                                   /* rts */
    return code;
}

static u32 build_scalers(void)
{
    const u16 *heights = DATA(HEIGHTS);
    u16 *code = (u16 *)SCALERS_AT;
    int i;
    for (i = 0; i < HEIGHT_COUNT; i++) {
        scalers[i].move = code;
        code = emit_rows(code, heights[i], 0);
        scalers[i].or_in = code;
        code = emit_rows(code, heights[i], 1);
    }
    return (u32)code;
}

/* ---- the floor and what is on it ----------------------------------------------------------------------------- */
#define THINGS_MAX (THING_COUNT + ACTOR_COUNT + 1)

typedef struct { u8 x, z, picture, gives; } Thing;
static Thing things[THINGS_MAX];
static u16 thing_count;

enum { A_STAND, A_PATROL, A_CHASE, A_SHOOT, A_PAIN, A_DIE, A_DEAD };
typedef struct {
    u16 x, z;
    u8 kind, face, state, health;
    u8 tile_x, tile_z;          /* the tile it walks to */
    u8 moving, alerted;
    s16 timer, wait;
    u16 walked;
} Actor;
static Actor actors[ACTOR_COUNT + 1];

typedef struct { u8 health, bites, speed, patrol_speed, score, drop, spare[2]; } Facts;
static const Facts *facts;
static const u8 *kind_frames;
static const u8 *turns;

enum { DOOR_RESTING, DOOR_OPENING, DOOR_CLOSING };
static u8 door_motion[64];
static u16 door_time[64];

static struct {
    s32 x, z;                   /* 256 to the tile */
    u16 angle;
    s16 health, ammo, lives;
    u32 score;
    u8 floor;
} me;
static u8 dirty;                /* the status bar wants drawing */
static u16 flash, hurt_flash, dead_time;
static u8 bench;

static void load_floor(void)
{
    const u8 *things_data = DATA(THINGS), *actor_data = DATA(ACTORS);
    int i;
    memcpy(map_ram, DATA(MAP), 4096);
    memset(map_ram + 4096, 0, 4096);
    for (i = 0; i < 64; i++)
        openness[i] = door_motion[i] = door_time[i] = 0;
    memcpy(things, things_data, THING_COUNT * sizeof(Thing));
    thing_count = THING_COUNT;
    for (i = 0; i < ACTOR_COUNT; i++) {
        const u8 *a = actor_data + 6 * i;
        Actor *m = &actors[i];
        memset(m, 0, sizeof *m);
        m->x = a[0] << 8 | 128;
        m->z = a[1] << 8 | 128;
        m->tile_x = a[0];
        m->tile_z = a[1];
        m->kind = a[2];
        m->face = a[3];
        m->state = a[4] ? A_PATROL : A_STAND;
        m->health = facts[a[2]].health;
    }
    me.x = START_X;
    me.z = START_Z;
    me.angle = START_ANGLE;
    me.health = 100;
    me.ammo = 8;
    dirty = 1;
    dead_time = 0;
}

/* Whether a tile stops someone walking. */
static int closed(int x, int z)
{
    u8 c = map_ram[z << 6 | x];
    if (!c)
        return 0;
    if (c & 0x80)
        return openness[c & 63] < 200;
    return 1;
}

static int someone_at(int x, int z, const Actor *but)
{
    int i;
    for (i = 0; i < ACTOR_COUNT; i++) {
        const Actor *a = &actors[i];
        if (a != but && a->state < A_DIE && (a->x >> 8) == x && (a->z >> 8) == z)
            return 1;
    }
    return 0;
}

static void open_door(int n)
{
    if (door_motion[n] != DOOR_OPENING && openness[n] < 256) {
        door_motion[n] = DOOR_OPENING;
        play(SND_DOOR_OPEN, 1);
    }
    door_time[n] = 0;
}

static void move_doors(int dt)
{
    const u8 *info = doorinfo;
    int n;
    for (n = 0; n < DOOR_COUNT; n++, info += 4) {
        if (door_motion[n] == DOOR_OPENING) {
            openness[n] += 5 * dt;
            if (openness[n] >= 256) {
                openness[n] = 256;
                door_motion[n] = DOOR_RESTING;
                door_time[n] = 0;
            }
        } else if (door_motion[n] == DOOR_CLOSING) {
            if (openness[n] <= 5 * dt) {
                openness[n] = 0;
                door_motion[n] = DOOR_RESTING;
            } else {
                openness[n] -= 5 * dt;
            }
        } else if (openness[n]) {
            door_time[n] += dt;
            if (door_time[n] > 250) {
                int x = info[0], z = info[1];
                int dx = (s32)(me.x >> 8) - x, dz = (s32)(me.z >> 8) - z;
                if (dx >= -1 && dx <= 1 && dz >= -1 && dz <= 1)
                    door_time[n] = 200;
                else if (!someone_at(x, z, 0)) {
                    door_motion[n] = DOOR_CLOSING;
                    play(SND_DOOR_CLOSE, 1);
                }
            }
        }
    }
}

/* Whether a straight line between two places is open. */
static int sees(int x0, int z0, int x1, int z1)
{
    int dx = x1 - x0, dz = z1 - z0;
    int ax = dx < 0 ? -dx : dx, az = dz < 0 ? -dz : dz;
    int steps = (ax > az ? ax : az) >> 6, i;
    int sx, sz, x = x0 << 4, z = z0 << 4;
    if (steps == 0)
        return 1;
    if (steps > 80)
        return 0;
    sx = (dx * 16) / steps;
    sz = (dz * 16) / steps;
    for (i = 1; i < steps; i++) {
        u8 c;
        x += sx;
        z += sz;
        c = map_ram[(z >> 12) << 6 | (x >> 12)];
        if (c && c != 65 && (!(c & 0x80) || openness[c & 63] < 128))
            return 0;
    }
    return 1;
}

static void alert(Actor *a)
{
    if (a->alerted || a->state >= A_DIE)
        return;
    a->alerted = 1;
    a->wait = 20 + (random_byte() & 31);
    play(facts[a->kind].bites ? SND_BARK : SND_HALT, 1);
    if (a->state != A_PAIN)
        a->state = A_CHASE;
}

static void hurt(int damage)
{
    if (dead_time || bench)
        return;
    if (damage <= 0)
        return;
    me.health -= damage;
    hurt_flash = 8;
    dirty = 1;
    play(SND_HURT, 1);
    if (me.health <= 0) {
        me.health = 0;
        dead_time = 120;
    }
}

/* The next tile on the way to the player: the straight way first, then the two beside it. */
static void choose_tile(Actor *a)
{
    static const s8 way_x[8] = { 1, 1, 0, -1, -1, -1, 0, 1 }, way_z[8] = { 0, 1, 1, 1, 0, -1, -1, -1 };
    static const s8 tries[6] = { 0, 1, -1, 2, -2, 3 };
    int x = a->x >> 8, z = a->z >> 8;
    int dx = (int)(me.x >> 8) - x, dz = (int)(me.z >> 8) - z;
    int ax = dx < 0 ? -dx : dx, az = dz < 0 ? -dz : dz;
    int sx = dx > 0 ? 1 : -1, sz = dz > 0 ? 1 : -1;
    int want, i;
    if (ax > 2 * az)
        want = sx > 0 ? 0 : 4;
    else if (az > 2 * ax)
        want = sz > 0 ? 2 : 6;
    else
        want = sz > 0 ? (sx > 0 ? 1 : 3) : (sx > 0 ? 7 : 5);
    for (i = 0; i < 6; i++) {
        int d = (want + tries[i]) & 7;
        int nx = x + way_x[d], nz = z + way_z[d];
        u8 c = map_ram[nz << 6 | nx];
        if (d & 1) {
            if (closed(nx, z) || closed(x, nz) || closed(nx, nz))
                continue;
        } else if (c & 0x80) {
            if (openness[c & 63] < 200) {
                open_door(c & 63);
                a->face = d * 2;
                return;
            }
        } else if (c) {
            continue;
        }
        if (someone_at(nx, nz, a) || (nx == (me.x >> 8) && nz == (me.z >> 8)))
            continue;
        a->tile_x = nx;
        a->tile_z = nz;
        a->face = d * 2;
        a->moving = 1;
        return;
    }
}

static void walk(Actor *a, int step)
{
    int tx = a->tile_x << 8 | 128, tz = a->tile_z << 8 | 128;
    int dx = tx - a->x, dz = tz - a->z;
    if (dx > step)
        dx = step;
    if (dx < -step)
        dx = -step;
    if (dz > step)
        dz = step;
    if (dz < -step)
        dz = -step;
    a->x += dx;
    a->z += dz;
    a->walked += step;
    if (a->x == tx && a->z == tz)
        a->moving = 0;
}

static void think(Actor *a, int dt)
{
    const Facts *f = &facts[a->kind];
    int dx, dz, far_x, far_z, far;
    if (a->state == A_DEAD)
        return;
    if (a->state == A_DIE) {
        a->timer += dt;
        if (a->timer >= 24)
            a->state = A_DEAD;
        return;
    }
    if (a->state == A_PAIN) {
        a->timer -= dt;
        if (a->timer <= 0)
            a->state = A_CHASE;
        return;
    }
    dx = (int)me.x - a->x;
    dz = (int)me.z - a->z;
    far_x = dx < 0 ? -dx : dx;
    far_z = dz < 0 ? -dz : dz;
    far = (far_x > far_z ? far_x : far_z) >> 8;
    if (!a->alerted) {
        /* noticed when near, or in front and in sight */
        if (far < 12 && !bench) {
            static const s8 face_x[16] = { 4, 4, 3, 2, 0, -2, -3, -4, -4, -4, -3, -2, 0, 2, 3, 4 };
            static const s8 face_z[16] = { 0, 2, 3, 4, 4, 4, 3, 2, 0, -2, -3, -4, -4, -4, -3, -2 };
            s32 ahead = mul(dx, face_x[a->face]) + mul(dz, face_z[a->face]);
            if ((far < 1 || ahead > 0) && sees(a->x, a->z, me.x, me.z))
                alert(a);
        }
        if (a->state == A_PATROL) {
            if (!a->moving) {
                static const s8 way_x[16] = { 1, 0, 0, 0, 0, 0, 0, 0, -1, 0, 0, 0, 0, 0, 0, 0 };
                static const s8 way_z[16] = { 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, -1, 0, 0, 0 };
                int x = a->x >> 8, z = a->z >> 8, nx, nz;
                u8 turn = turns[z << 6 | x], c;
                if (turn)
                    a->face = turn - 1;
                nx = x + way_x[a->face];
                nz = z + way_z[a->face];
                c = map_ram[nz << 6 | nx];
                if ((c & 0x80) && openness[c & 63] < 200)
                    open_door(c & 63);
                else if (!closed(nx, nz) && !someone_at(nx, nz, a)) {
                    a->tile_x = nx;
                    a->tile_z = nz;
                    a->moving = 1;
                }
            }
            if (a->moving)
                walk(a, f->patrol_speed * dt);
        }
        return;
    }
    if (a->state == A_SHOOT) {
        s16 before = a->timer;
        a->timer += dt;
        if (before < 20 && a->timer >= 20) {
            play(f->bites ? SND_BITE : SND_ENEMY_SHOT, 0);
            if (f->bites) {
                if (far_x < 320 && far_z < 320 && random_byte() < 180)
                    hurt(random_byte() >> 4);
            } else if (sees(a->x, a->z, me.x, me.z) && random_byte() < 160 - far * 16) {
                hurt(random_byte() >> (far < 2 ? 2 : far < 4 ? 3 : 4));
            }
        }
        if (a->timer >= 32) {
            a->state = A_CHASE;
            a->wait = 40 + (random_byte() & 63);
        }
        return;
    }
    a->state = A_CHASE;
    if (a->wait > 0) {
        a->wait -= dt;
    } else if (!dead_time) {
        int in_reach = f->bites ? far_x < 290 && far_z < 290 : far < 6;
        if (in_reach && random_byte() < 64 && sees(a->x, a->z, me.x, me.z)) {
            a->state = A_SHOOT;
            a->timer = 0;
            a->moving = 0;
            return;
        }
    }
    if (!a->moving) {
        if (far_x < 280 && far_z < 280)
            return;
        choose_tile(a);
    }
    if (a->moving)
        walk(a, f->speed * dt);
}

/* What the player's shot does to the one in the middle of the view. */
static Actor *aimed;            /* found while drawing */
static u16 aimed_depth;

static void shoot(void)
{
    int i;
    play(SND_PISTOL, 0);
    me.ammo--;
    dirty = 1;
    for (i = 0; i < ACTOR_COUNT; i++) {
        Actor *a = &actors[i];
        int dx = ((int)a->x - (int)me.x) >> 8, dz = ((int)a->z - (int)me.z) >> 8;
        if (dx > -9 && dx < 9 && dz > -9 && dz < 9 && !a->alerted && sees(a->x, a->z, me.x, me.z))
            alert(a);
    }
    if (aimed && aimed->state < A_DIE) {
        Actor *a = aimed;
        int far = aimed_depth >> 8, damage = 0;
        if (far < 4 || random_byte() / 12 >= far)
            damage = random_byte() / (far < 2 ? 4 : 6);
        if (!a->alerted)
            damage *= 2;
        if (!damage)
            return;
        if (damage >= a->health) {
            const Facts *f = &facts[a->kind];
            a->state = A_DIE;
            a->timer = 0;
            a->health = 0;
            me.score += f->score * 100;
            play(f->bites ? SND_DOG_DIES : SND_SCREAM, 1);
            if (f->drop && thing_count < THINGS_MAX) {
                Thing *t = &things[thing_count++];
                t->x = a->x >> 8;
                t->z = a->z >> 8;
                t->picture = CLIP_PICTURE;
                t->gives = 5;
            }
        } else {
            alert(a);
            a->health -= damage;
            if (!facts[a->kind].bites) {
                a->state = A_PAIN;
                a->timer = 10;
            }
        }
    }
}

static void pick_up(void)
{
    int x = me.x >> 8, z = me.z >> 8, i;
    Thing *t = things;
    for (i = 0; i < thing_count; i++, t++) {
        int taken = 1;
        if (!t->gives || t->x != x || t->z != z)
            continue;
        switch (t->gives) {
        case 1: case 2: case 3: case 16:
            if (me.health >= (t->gives == 16 ? 11 : 100))
                taken = 0;
            else
                me.health += t->gives == 1 ? 4 : t->gives == 2 ? 10 : t->gives == 3 ? 25 : 1;
            break;
        case 4: case 5: case 6:
            if (me.ammo >= 99)
                taken = 0;
            else
                me.ammo += t->gives == 4 ? 8 : t->gives == 5 ? 4 : 6;
            break;
        case 7: me.score += 100; break;
        case 8: me.score += 500; break;
        case 9: me.score += 1000; break;
        case 10: me.score += 5000; break;
        case 11: me.health = 100; me.ammo += 25; me.lives++; break;
        default: taken = 0;
        }
        if (me.health > 100)
            me.health = 100;
        if (me.ammo > 99)
            me.ammo = 99;
        if (taken) {
            t->gives = 0;
            t->x = t->z = 0;
            flash = 4;
            dirty = 1;
        }
    }
}

/* ---- the status bar ------------------------------------------------------------------------------------------ */
static void paste(const u8 *from, int width_bytes, int rows, int x_byte, int y)
{
    u8 *to = (u8 *)BAR_AT + y * ROW_BYTES + x_byte;
    int r, p, b;
    for (r = 0; r < rows; r++, to += ROW_BYTES)
        for (p = 0; p < 4; p++)
            for (b = 0; b < width_bytes; b++)
                to[p * 40 + b] = *from++;
}

/* `places` digits ending before byte `right`. */
static void number(u32 value, int places, int right)
{
    const u8 *digits = DATA(DIGITS);
    int i;
    for (i = 0; i < places; i++) {
        u32 high = value / 10;
        int glyph = i && !value ? 0 : 1 + (value - high * 10);
        paste(digits + glyph * 64, 1, 16, right - 1 - i, 16);
        value = high;
    }
}

static u8 shown_face = 0xff;
static void draw_status(void)
{
    static u32 last_score = 0xffffffff;
    static s16 last_health = -1, last_ammo = -1, last_lives = -1;
    int face = me.health == 0 ? 7 : (100 - me.health) / 16;
    if (me.score != last_score)
        number(last_score = me.score, 6, 12);
    if (me.health != last_health)
        number(last_health = me.health, 3, 24);
    if (me.ammo != last_ammo)
        number(last_ammo = me.ammo, 3, 29);
    if (me.lives != last_lives)
        number(last_lives = me.lives, 1, 15);
    if (face != shown_face) {
        shown_face = face;
        paste((const u8 *)DATA(FACES) + face * 384, 3, 32, 17, 4);
    }
    dirty = 0;
}

/* ---- drawing the things -------------------------------------------------------------------------------------- */
typedef struct {
    u16 depth;
    s16 left, width;            /* in columns */
    u16 height;                 /* in rows */
    const u8 *picture;
    Actor *actor;
} Shape;
#define SHAPES 40
static Shape shapes[SHAPES];
static u8 order[SHAPES];
static u8 shape_count;

/* Notes a picture standing at a place, if it is in front and on the screen. */
static void project(u16 x, u16 z, u8 picture, Actor *actor, s16 cosine, s16 sinus)
{
    s16 dx = x - (u16)me.x, dz = z - (u16)me.z;
    s32 depth = (mul(dx, cosine) + mul(dz, sinus)) >> 14;
    s32 side, column;
    u16 height, width, at;
    Shape *s;
    if (depth < 100 || depth > 24000)
        return;
    side = (mul(dz, cosine) - mul(dx, sinus)) >> 14;
    if (side > depth || -side > depth)
        return;
    /* FOCAL_X256 is in columns; the quotient stays within 32 +- 43 */
    column = 32 + (mul(side, FOCAL_X256 >> 8) * 256 + mul(side, FOCAL_X256 & 255)) / (s16)depth / 256;
    height = div16((u32)HEIGHT_SCALE << 8, depth);
    width = div16((u32)(FOCAL_X256 >> 4) * 16, depth);    /* a tile across */
    if (!height || !width)
        return;
    if (column - width / 2 >= COLUMNS || column + width / 2 < 0)
        return;
    if (shape_count == SHAPES)
        return;
    at = shape_count++;
    s = &shapes[at];
    s->depth = depth;
    s->left = column - width / 2;
    s->width = width;
    s->height = height;
    s->picture = CHIPDATA(PICTURES) + (u32)picture * 1088;
    s->actor = actor;
    while (at && shapes[order[at - 1]].depth < depth) {
        order[at] = order[at - 1];
        at--;
    }
    order[at] = shape_count - 1;
}

static const u8 *actor_picture(const Actor *a)
{
    return kind_frames + a->kind * 32;
}

static u8 frame_of(const Actor *a)
{
    const u8 *f = actor_picture(a);
    int view, to;
    s16 dx, dz;
    switch (a->state) {
    case A_DEAD: return f[31];
    case A_DIE: return f[28 + (a->timer >> 3)];
    case A_PAIN: return f[24];
    case A_SHOOT: return f[25 + (a->timer >= 20 ? 2 : a->timer >= 10)];
    }
    /* which of eight sides is turned to the player */
    dx = me.x - a->x;
    dz = me.z - a->z;
    {
        int ax = dx < 0 ? -dx : dx, az = dz < 0 ? -dz : dz;
        if (ax > 2 * az)
            to = dx > 0 ? 0 : 8;
        else if (az > 2 * ax)
            to = dz > 0 ? 4 : 12;
        else
            to = dz > 0 ? (dx > 0 ? 2 : 6) : (dx > 0 ? 14 : 10);
    }
    view = ((a->face - to + 17) >> 1) & 7;
    return f[(a->moving ? (a->walked & 64 ? 16 : 8) : 0) + view];
}

static const u8 no_texels[32];

static void draw_shape(u8 *screen, const Shape *s)
{
    const u8 *ends = s->picture, *texels = s->picture + 64;
    u32 ustep = div16(32u << 8, s->width), vstep = div16(32u << 8, s->height);
    int top = (ROWS - (int)s->height) / 2;
    int first = s->left < 0 ? 0 : s->left;
    int end = s->left + s->width > COLUMNS ? COLUMNS : s->left + s->width;
    int x;
    if (end <= first)
        return;
    for (x = first & ~1; x < end; x += 2) {
        const u8 *part[2] = { no_texels, no_texels };
        int low = 32, high = 0, h, y0, y1;
        u32 v;
        for (h = 0; h < 2; h++) {
            int column = x + h, u;
            if (column < first || column >= end || zbuf[column] < s->depth)
                continue;
            u = (u32)mul(column - s->left, ustep) >> 8;
            if (u > 31)
                u = 31;
            if (ends[2 * u + 1] <= ends[2 * u])
                continue;
            part[h] = texels + u * 32;
            if (ends[2 * u] < low)
                low = ends[2 * u];
            if (ends[2 * u + 1] > high)
                high = ends[2 * u + 1];
        }
        if (high <= low)
            continue;
        /* the rows whose middles fall on texel rows low to high */
        y0 = top + (mul(low, s->height) >> 5);
        y1 = top + (mul(high, s->height) >> 5);
        if (y0 < 0)
            y0 = 0;
        if (y1 > ROWS)
            y1 = ROWS;
        if (y1 <= y0)
            continue;
        v = (u32)(y0 - top) * vstep + (vstep >> 1);
        plot_pair(screen + 4 + (x >> 1) + mul(y0, ROW_BYTES), part[0], part[1], y1 - y0, v, vstep);
    }
}

static void draw_things(u8 *screen)
{
    const u8 *seen = map_ram + 4096;
    s16 cosine = cos_of(me.angle), sinus = sin_of(me.angle);
    int i;
    shape_count = 0;
    for (i = 0; i < thing_count; i++) {
        const Thing *t = &things[i];
        if (t->x && seen[t->z << 6 | t->x] == cast_stamp)
            project(t->x << 8 | 128, t->z << 8 | 128, t->picture, 0, cosine, sinus);
    }
    for (i = 0; i < ACTOR_COUNT; i++) {
        Actor *a = &actors[i];
        if (seen[(a->z >> 8) << 6 | (a->x >> 8)] == cast_stamp)
            project(a->x, a->z, frame_of(a), a, cosine, sinus);
    }
    aimed = 0;
    for (i = 0; i < shape_count; i++) {
        const Shape *s = &shapes[order[i]];
        draw_shape(screen, s);
        if (s->actor && s->actor->state < A_DIE) {
            /* nearer ones come later and take its place */
            int middle = s->left + s->width / 2;
            if (middle - s->width / 4 <= 33 && middle + s->width / 4 >= 31 && zbuf[32] >= s->depth) {
                aimed = s->actor;
                aimed_depth = s->depth;
            }
        }
    }
}

/* ---- input --------------------------------------------------------------------------------------------------- */
enum { K_W = 0x11, K_A = 0x20, K_S = 0x21, K_D = 0x22, K_SPACE = 0x40, K_UP = 0x4c, K_DOWN = 0x4d, K_RIGHT = 0x4e,
       K_LEFT = 0x4f, K_F1 = 0x50, K_F2 = 0x51, K_LSHIFT = 0x60, K_RSHIFT = 0x61, K_CTRL = 0x63, K_LALT = 0x64 };

static u8 mouse_x, mouse_y, use_held;

/* Tries a move; each direction on its own, so one slides along walls. */
static int blocked_at(s32 x, s32 z)
{
    const int r = 72;
    return closed((x - r) >> 8, (z - r) >> 8) || closed((x + r) >> 8, (z - r) >> 8) || closed((x - r) >> 8, (z + r) >> 8)
        || closed((x + r) >> 8, (z + r) >> 8) || someone_at(x >> 8, z >> 8, 0);
}

static void use(void)
{
    s16 c = cos_of(me.angle), s = sin_of(me.angle);
    int ac = c < 0 ? -c : c, as = s < 0 ? -s : s;
    int x = me.x >> 8, z = me.z >> 8;
    u8 cell;
    if (ac > as)
        x += c > 0 ? 1 : -1;
    else
        z += s > 0 ? 1 : -1;
    cell = map_ram[z << 6 | x];
    if (cell & 0x80) {
        int n = cell & 63;
        if (doorinfo[4 * n + 3] == 0 || doorinfo[4 * n + 3] == 3) {
            if (door_motion[n] == DOOR_OPENING || openness[n] == 256) {
                door_motion[n] = DOOR_CLOSING;
                play(SND_DOOR_CLOSE, 1);
            } else {
                open_door(n);
            }
        }
    }
}

static int controls(int dt)
{
    u16 stick = JOY1DAT;
    u8 mx = JOY0DAT, my = JOY0DAT >> 8;
    int forward = 0, turn = 0, strafe = 0, fire = 0, want_use = 0, run;
    s8 moved_x = mx - mouse_x, moved_y = my - mouse_y;
    mouse_x = mx;
    mouse_y = my;
    run = keys[K_LSHIFT] || keys[K_RSHIFT];
    if (keys[K_UP] || keys[K_W] || ((stick >> 8 ^ stick >> 9) & 1))
        forward = 1;
    if (keys[K_DOWN] || keys[K_S] || ((stick ^ stick >> 1) & 1))
        forward = -1;
    if (keys[K_LEFT] || (stick & 0x0200))
        turn = -1;
    if (keys[K_RIGHT] || (stick & 0x0002))
        turn = 1;
    if (keys[K_A])
        strafe = -1;
    if (keys[K_D])
        strafe = 1;
    if (keys[K_LALT] && turn) {
        strafe = turn;
        turn = 0;
    }
    me.angle = (me.angle + moved_x * 2) & 2047;
    if (moved_y < -2)
        forward = 1;
    if (moved_y > 2)
        forward = -1;
    if (keys[K_CTRL] || !(CIAA_PRA & 0x80) || !(CIAA_PRA & 0x40))
        fire = 1;
    if (keys[K_SPACE] || !(POTGOR & 0x4000) || !(POTGOR & 0x0400))
        want_use = 1;
    if (dead_time)
        return 0;
    me.angle = (me.angle + turn * (run ? 24 : 14) * dt) & 2047;
    if (forward || strafe) {
        int speed = (run ? 24 : 15) * dt;
        s16 c = cos_of(me.angle), s = sin_of(me.angle);
        s32 dx = (mul(c, forward * speed) - mul(s, strafe * speed)) >> 14;
        s32 dz = (mul(s, forward * speed) + mul(c, strafe * speed)) >> 14;
        /* never more than a third of a tile at a time */
        dx = dx > 96 ? 96 : dx < -96 ? -96 : dx;
        dz = dz > 96 ? 96 : dz < -96 ? -96 : dz;
        if (!blocked_at(me.x + dx, me.z))
            me.x += dx;
        if (!blocked_at(me.x, me.z + dz))
            me.z += dz;
    }
    if (want_use && !use_held)
        use();
    use_held = want_use;
    return fire;
}

/* ---- the machine --------------------------------------------------------------------------------------------- */
static void blit_wait(void)
{
    (void)DMACONR;
    while (DMACONR & 0x4000)
        ;
}

static void clear_view(u8 *screen)
{
    blit_wait();
    BLTCON0 = 0x0100;
    BLTCON1 = 0;
    BLTDMOD = 8;
    BLTDPT = (u32)screen + 4;
    BLTSIZE = (ROWS * 4) << 6 | 16;
}

static void set_up(void)
{
    int i, p, b;
    INTENA = 0x7fff;
    DMACON = 0x7fff;
    INTREQ = 0x7fff;
    ADKCON = 0x7fff;
    for (i = 2; i < 64; i++)
        REG32(i * 4) = (u32)unexpected;
    REG32(0x68) = (u32)ports_entry;
    REG32(0x6c) = (u32)vbl_entry;

    mapmem = map_ram;
    sine = DATA(SIN);
    delta = DATA(DELTA);
    colangle = DATA(COLANGLE);
    colcos = DATA(COLCOS);
    heightof = DATA(HEIGHTOF);
    walltex = DATA(WALLTEX);
    doorinfo = DATA(DOORS);
    doortex = DATA(DOORTEX);
    jamb_ns = JAMB_NS;
    jamb_ew = JAMB_EW;
    facts = DATA(KINDFACTS);
    kind_frames = DATA(KINDFRAMES);
    turns = DATA(TURNS);
    for (i = 0; i < 64; i++)
        texbase[i] = (u32)gamedata + D_TEXTURES + (u32)i * 12288;
    for (i = 0; i < 256; i++) {
        int left = i >> 4, right = i & 15;
        u32 planes = 0;
        for (p = 0; p < 4; p++)
            planes = planes << 8 | ((left >> p & 1) ? 0xf0 : 0) | ((right >> p & 1) ? 0x0f : 0);
        pairtab[i].planes = planes;
        pairtab[i].keep = (left ? 0 : 0xf0) | (right ? 0 : 0x0f);
    }

    /* the three views have a border of colour 15 left and right */
    for (i = 0; i < 3; i++) {
        u8 *row = views[i];
        for (p = 0; p < ROWS * 4; p++, row += 40)
            for (b = 0; b < 40; b++)
                row[b] = b < 4 || b >= 36 ? 0xff : 0;
    }
    memset((void *)NOSPRITE_AT, 0, 16);
    memset((void *)SILENCE_AT, 0, 16);
    memcpy((void *)BAR_AT, DATA(BAR), 6400);
    build_copper();
    point_copper();
    build_scalers();

    COP1LC = COPPER_AT;
    COPJMP1 = 0;
    DMACON = 0x83e0;            /* bitplanes, copper, blitter, sprites */
    CIAA_DDRA = 3;
    CIAB_ICR = 0x7f;
    CIAA_ICR = 0x7f;
    CIAA_ICR = 0x88;            /* the keyboard */
    (void)CIAA_ICR;
    POTGO = 0xff00;
    INTREQ = 0x7fff;
    INTENA = 0xc028;
    __asm__("move.w #0x2000,%sr");
}

/* Pictures a second in tenths, over the last second or so. */
static u32 rate_frames, rate_pictures;
static u8 show_rate;

int main(void)
{
    u32 last, bench_start = 0;
    u16 bench_pictures = 0;
    u8 drawing = 1, fire_time = 0, fire_held = 0, fired = 0;

    set_up();
    me.lives = 3;
    me.floor = 1;
    load_floor();
    number(me.floor, 2, 4);
    draw_status();
    last = frames;
    rate_frames = last;
    mouse_x = JOY0DAT;
    mouse_y = JOY0DAT >> 8;
#ifdef BENCH_AT_START
    bench = 1;
    bench_start = frames;
#endif

    for (;;) {
        u32 now;
        int dt, i, fire;
        u8 *screen;

        /* a picture that is neither shown nor waiting to be */
        for (drawing = 0; drawing == shown || drawing == ready; drawing++)
            ;
        screen = views[drawing];
        now = frames;
        dt = now - last;
        last = now;
        if (dt > 8)
            dt = 8;
        if (dt < 1)
            dt = 1;

        fire = controls(dt);
        if (pressed[K_F1]) {
            pressed[K_F1] = 0;
            show_rate = !show_rate;
            if (!show_rate)
                number(me.floor, 2, 4);
        }
        if (pressed[K_F2]) {
            /* a measured run: twice around, nobody moving */
            pressed[K_F2] = 0;
            load_floor();
            bench = 1;
            bench_start = frames;
            bench_pictures = 0;
        }
        if (bench) {
            /* a fixed angle for each picture, so that every run draws the same */
            me.angle = (START_ANGLE + bench_pictures * 16) & 2047;
            dt = 1;
        }

        if (!dead_time) {
            if (fire_time) {
                fire_time += dt;
                if (!fired && fire_time > 8) {
                    fired = 1;
                    shoot();
                }
                gun_frame = 1 + (fire_time - 1) / 6;
                if (fire_time > 24) {
                    fire_time = 0;
                    gun_frame = 0;
                }
            } else if (fire && !fire_held) {
                if (me.ammo) {
                    fire_time = 1;
                    fired = 0;
                }
                if (!aimed)
                    use();      /* a joystick has one button */
            }
            fire_held = fire;
        }
        move_doors(dt);
        for (i = 0; i < ACTOR_COUNT; i++)
            think(&actors[i], dt);
        pick_up();
        if (dead_time) {
            hurt_flash = 8;
            if (dead_time <= dt) {
                if (me.lives)
                    me.lives--;
                else {
                    me.lives = 3;
                    me.score = 0;
                }
                load_floor();
                hurt_flash = 0;
            } else {
                dead_time -= dt;
            }
        }

        /* the flash of damage or of a find is on the border */
        {
            u16 colour = ((const u16 *)DATA(VIEWPAL))[15];
            if (flash)
                colour = 0x0dd5, flash = flash > dt ? flash - dt : 0;
            if (hurt_flash)
                colour = 0x0b00, hurt_flash = hurt_flash > dt ? hurt_flash - dt : 0;
            copper[19] = colour;        /* COLOR00 of the top border */
        }

        clear_view(screen);
        if (!++cast_stamp) {
            memset(map_ram + 4096, 0, 4096);
            cast_stamp = 1;
        }
        cast_px = me.x;
        cast_pz = me.z;
        cast_angle = me.angle;
        cast_all();
        blit_wait();
        draw_walls(screen);
        draw_things(screen);
        ready = drawing;

        rate_pictures++;
        if (show_rate && frames - rate_frames >= 50) {
            u32 tenths = rate_pictures * 500 / (frames - rate_frames);
            number(tenths / 10, 2, 4);
            rate_frames = frames;
            rate_pictures = 0;
        } else if (frames - rate_frames > 100) {
            rate_frames = frames;
            rate_pictures = 0;
        }
        if (bench && ++bench_pictures == 256) {
            /* pictures a second in hundredths, in the score */
            u32 took = frames - bench_start;
            bench = 0;
            me.angle = START_ANGLE;
            me.score = 256 * 5000 / took;
        }
        if (dirty)
            draw_status();
    }
}
