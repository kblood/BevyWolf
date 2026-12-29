/* The floor, those on it and the player, and the picture of them. Rules follow crates/wolf-core in whole numbers, as in
 * the Amiga 1200 version; doors, sight and walking are shared with it (m68k/rules.h). Time is counted in fiftieths.
 *
 * The view is 64 columns of four dots and 72 rows of two lines, drawn straight into four bitplanes. A wall is kept as one
 * byte a texel; the columns that are looked at are made ready for the scalers when they are first met, and stay in
 * whatever memory is left over (column_at). So the walls of a floor take a twelfth of what they would all take ready. */
#include "game.h"

void cast_all(void);
void draw_walls(u8 *screen);
void plot_pair(u8 *screen, const u8 *left, const u8 *right, u32 rows, u32 v, u32 step);
u16 find_seen(const u16 *cells, u32 count, const u8 *seen, u32 stamp, u16 *found);
void expand_column(const u8 *colours, u8 *to, const u32 *wide);

/* ---- what the assembler reads -------------------------------------------------------------------------------------- */
u8 map_ram[8192];               /* 4096 cells, then 4096 stamps of what has been seen */
u8 *mapmem;
u8 cast_stamp;
u16 cast_px, cast_pz, cast_angle;
const s16 *sine, *colangle;
const u16 *delta, *colcos;
const u8 *heightof, *walltex, *doorinfo, *doortex;
u16 openness[64];
u16 jamb_ew, jamb_ns;
u16 colh[COLUMNS];
const u8 *colptr[COLUMNS];
u16 zbuf[COLUMNS];
struct { void *move, *or_in; } scalers[HEIGHT_COUNT];
struct { u32 planes; u8 keep, pad[3]; } pairtab[256];
u8 *column_at[WALLS_MAX * 32];  /* by wall page and column: ready for the scalers, or 0 */

const u8 *font;
const u16 *title_palette;

/* ---- the data ------------------------------------------------------------------------------------------------------ */
static const u8 *common;
static u8 *floor_file;          /* the floor one is on, with its walls and pictures */
static const u8 *walls, *pictures, *look;
static u16 wall_pages, picture_count;
static const u8 *digits, *faces, *keys_art, *weapon_icons, *gun_table, *gun_sprites;

static const u8 *part(const u8 *file, int n) { return file + be32(file + 4 * n); }

/* ---- numbers -------------------------------------------------------------------------------------------------------- */
static s16 sin_of(u16 a) { return sine[a & 2047]; }
static s16 cos_of(u16 a) { return sine[(a + 512) & 2047]; }

/* enemies leave locked doors shut */
#define DOOR_LOCKED(n) (doorinfo[4 * (n) + 3] == 1 || doorinfo[4 * (n) + 3] == 2)

static u32 seed = 0x2a6d365b;
#define RULES_RANDOM
#include "../../m68k/rules.h"

/* ---- the floor and what is on it ------------------------------------------------------------------------------------ */
#define THINGS_MAX 640
#define ACTORS_MAX 180
#define DOORS_MAX 64

typedef struct { u8 x, z, gives, pad; u16 page; } Thing;
static Thing things[THINGS_MAX];
static u16 thing_count;
static u16 thing_cell[THINGS_MAX];       /* the tile each lies on, z * 64 + x; kept beside for a quick look at all */

enum { A_STAND, A_PATROL, A_CHASE, A_SHOOT, A_PAIN, A_DIE, A_DEAD };
typedef struct {
    u16 x, z;
    u8 kind, face, state, alerted;
    u8 tile_x, tile_z;          /* the tile it walks to */
    u8 moving, pad;
    u16 health;
    s16 timer, wait;
    u16 walked;
} Actor;
static Actor actors[ACTORS_MAX];
static u16 actor_count;
static u16 actor_cell[ACTORS_MAX];
#define ACTOR_COUNT actor_count
#define CELL(a) (((a)->z >> 8) << 6 | ((a)->x >> 8))
static u16 door_count;
#define DOOR_COUNT door_count

typedef struct {
    u16 health[4];
    u8 speed, patrol_speed, score, flags, drop, shot, alert, death, projectile, morph, reaction, pain, attacks, dying;
    u8 shoot_time, die_time;
} Facts;
enum { F_BITES = 1, F_BOSS = 2, F_ROTATES = 4, F_FLIES = 8, F_VICTORY = 16 };
static const Facts *facts;
static const u16 *kind_frames;
static const u8 *turns;

enum { DOOR_RESTING, DOOR_OPENING, DOOR_CLOSING };
static u8 door_motion[DOORS_MAX];
static u16 door_time[DOORS_MAX];

struct Me me;
struct Stats stats;
u8 difficulty = 2;

static u8 dirty;                /* the status bar wants drawing */
static u16 flash, hurt_flash, dead_time, leave_time, victory_time;
static u8 leave_as;
static u8 bench, show_rate;

#define SND_DOOR_OPEN SND_OPENDOOR
#define SND_DOOR_CLOSE SND_CLOSEDOOR

#define RULES_DOORS
#include "../../m68k/rules.h"

static void alert(Actor *a)
{
    const Facts *f = &facts[a->kind];
    if (a->alerted || a->state >= A_DIE)
        return;
    a->alerted = 1;
    a->wait = f->reaction * (1 + (random_byte() & 3)) + (random_byte() & 15);
    if (f->alert != 255)
        play(f->alert, 1);
    if (a->state != A_PAIN)
        a->state = A_CHASE;
}

static void hurt(int damage)
{
    if (dead_time || bench || leave_time)
        return;
    if (difficulty == 0)
        damage >>= 2;
    if (damage <= 0)
        return;
    me.health -= damage;
    hurt_flash = 10;
    dirty = 1;
    play(SND_TAKEDAMAGE, 1);
    if (me.health <= 0) {
        me.health = 0;
        dead_time = 120;
        play(SND_PLAYERDEATH, 0);
    }
}

#define RULES_WALKING
#include "../../m68k/rules.h"

/* ---- shots that fly -------------------------------------------------------------------------------------------------- */
#define FLIGHTS 16
typedef struct { u16 x, z; s16 dx, dz; u8 kind; } Flight;
static Flight flights[FLIGHTS];
static u16 shot_pages[3];

static u16 length_of(int dx, int dz)
{
    int ax = dx < 0 ? -dx : dx, az = dz < 0 ? -dz : dz;
    return ax > az ? ax + (az * 3 >> 3) : az + (ax * 3 >> 3);
}

static void throw(const Actor *a, int kind)
{
    static const u8 speed[3] = { 41, 20, 41 };
    int i, dx = (int)me.x - a->x, dz = (int)me.z - a->z, far = length_of(dx, dz);
    if (!far)
        return;
    for (i = 0; i < FLIGHTS; i++)
        if (!flights[i].kind) {
            flights[i].kind = kind;
            flights[i].x = a->x;
            flights[i].z = a->z;
            flights[i].dx = divs16((s32)dx * speed[kind - 1], far);
            flights[i].dz = divs16((s32)dz * speed[kind - 1], far);
            return;
        }
}

static void fly(int dt)
{
    int i, step;
    for (i = 0; i < FLIGHTS; i++) {
        Flight *f = &flights[i];
        if (!f->kind)
            continue;
        for (step = 0; step < dt && f->kind; step++) {
            int dx, dz;
            f->x += f->dx;
            f->z += f->dz;
            dx = (int)me.x - f->x;
            dz = (int)me.z - f->z;
            if (dx > -128 && dx < 128 && dz > -128 && dz < 128) {
                int r = random_byte();
                hurt(f->kind == 1 ? 20 + (r & 31) : f->kind == 2 ? r & 31 : 30 + (r & 31));
                f->kind = 0;
            } else if (closed(f->x >> 8, f->z >> 8)) {
                f->kind = 0;
            }
        }
    }
}

/* ---- thinking -------------------------------------------------------------------------------------------------------- */
static void attack_frame(Actor *a, const Facts *f, int far_x, int far_z, int far)
{
    if (f->shot != 255)
        play(f->shot, 0);
    if (f->flags & F_BITES) {
        if (far_x < 320 && far_z < 320 && random_byte() < 180)
            hurt(random_byte() >> 4);
    } else if (f->projectile) {
        throw(a, f->projectile);
    } else if (sees(a->x, a->z, me.x, me.z)) {
        /* soldiers of the black sort and bosses aim better */
        int aim = f->score >= 5 ? far * 2 / 3 : far;
        if (random_byte() < 160 - aim * 16)
            hurt(random_byte() >> (aim < 2 ? 2 : aim < 4 ? 3 : 4));
    }
}

static u16 step_count;

static void think(Actor *a, int dt)
{
    const Facts *f = &facts[a->kind];
    int dx, dz, far_x, far_z, far;
    if (a->state == A_DIE) {
        a->timer += dt;
        if (a->timer >= f->die_time * f->dying) {
            a->state = A_DEAD;
            if (f->morph != 255) {
                /* out of the dead one steps another */
                a->kind = f->morph;
                a->health = facts[a->kind].health[difficulty];
                a->state = A_CHASE;
                a->alerted = 1;
                a->moving = 0;
                a->wait = 60;
                stats.enemies++;
                if (facts[a->kind].alert != 255)
                    play(facts[a->kind].alert, 1);
            }
        }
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
        if (far < 12 && !bench && (a->state == A_STAND || !((step_count ^ (u16)((u32)a >> 2)) & 3))) {
            static const s8 face_x[16] = { 4, 4, 3, 2, 0, -2, -3, -4, -4, -4, -3, -2, 0, 2, 3, 4 };
            static const s8 face_z[16] = { 0, 2, 3, 4, 4, 4, 3, 2, 0, -2, -3, -4, -4, -4, -3, -2 };
            s32 ahead = mul(dx, face_x[a->face]) + mul(dz, face_z[a->face]);
            if ((far < 1 || ahead > 0) && sees(a->x, a->z, me.x, me.z))
                alert(a);
        }
        if (a->state == A_PATROL) {
            if (!a->moving) {
                static const s8 way_x[16] = { 1, 1, 1, 0, 0, 0, -1, -1, -1, -1, -1, 0, 0, 0, 1, 1 };
                static const s8 way_z[16] = { 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, -1, -1, -1, -1, -1, 0 };
                int x = a->x >> 8, z = a->z >> 8, nx, nz;
                u8 turn = turns[z << 6 | x], c;
                if (turn)
                    a->face = turn - 1;
                nx = x + way_x[a->face];
                nz = z + way_z[a->face];
                c = map_ram[nz << 6 | nx];
                if ((c & 0x80) && openness[c & 63] < 200) {
                    if (!DOOR_LOCKED(c & 63))
                        open_door(c & 63);
                } else if (!closed(nx, nz) && !someone_at(nx, nz, a)) {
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
        int before = div16(a->timer, f->shoot_time), now;
        a->timer += dt;
        now = div16(a->timer, f->shoot_time);
        if (now != before) {
            int fires;
            if (f->flags & F_BITES || f->projectile)
                fires = now == 1;
            else if (f->attacks >= 4)
                fires = (now & 1) && now < f->attacks;
            else
                fires = now == f->attacks - 1;
            if (fires)
                attack_frame(a, f, far_x, far_z, far);
        }
        if (now >= f->attacks) {
            a->state = A_CHASE;
            a->wait = f->flags & F_BOSS ? 16 + (random_byte() & 31) : 40 + (random_byte() & 63);
        }
        return;
    }
    a->state = A_CHASE;
    if (a->wait > 0) {
        a->wait -= dt;
    } else if (!dead_time) {
        int in_reach = f->flags & F_BITES ? far_x < 290 && far_z < 290 : far < (f->flags & F_BOSS ? 8 : 6);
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

static Thing *drop_thing(int x, int z, int page, int gives)
{
    Thing *t;
    if (thing_count == THINGS_MAX)
        return 0;
    t = &things[thing_count++];
    t->x = x;
    t->z = z;
    t->page = page;
    t->gives = gives;
    thing_cell[t - things] = z << 6 | x;
    return t;
}

static u16 drop_pages[3];       /* clip, machine gun, gold key */

static void add_score(u32 points)
{
    me.score += points;
    while (me.score >= me.extra) {
        me.extra += 40000;
        me.lives++;
        play(SND_BONUS1UP, 0);
    }
    dirty = 1;
}

static void wound(Actor *a, int damage)
{
    const Facts *f = &facts[a->kind];
    if (damage >= a->health) {
        a->state = A_DIE;
        a->timer = 0;
        a->health = 0;
        a->moving = 0;
        stats.kills++;
        add_score((u32)f->score * 100);
        play(f->death, 1);
        if (f->drop == 3)
            drop_thing(a->x >> 8, a->z >> 8, drop_pages[2], 12);
        else if (f->drop == 2 && !(me.owned & 4))
            drop_thing(a->x >> 8, a->z >> 8, drop_pages[1], 6);
        else if (f->drop)
            drop_thing(a->x >> 8, a->z >> 8, drop_pages[0], 5);
        if (f->flags & F_VICTORY && f->morph == 255)
            victory_time = 150;
    } else {
        alert(a);
        a->health -= damage;
        if (f->pain) {
            a->state = A_PAIN;
            a->timer = 10;
        }
    }
}

/* What the player's shot does to the one in the middle of the view. */
static Actor *aimed;            /* found while drawing */
static u16 aimed_depth;

static void attack(void)
{
    int i, knife = me.weapon == 0;
    static const u8 sound[4] = { SND_ATKKNIFE, SND_ATKPISTOL, SND_ATKMACHINEGUN, SND_ATKGATLING };
    play(sound[me.weapon], 0);
    if (!knife) {
        me.ammo--;
        dirty = 1;
        for (i = 0; i < ACTOR_COUNT; i++) {
            Actor *a = &actors[i];
            int dx = ((int)a->x - (int)me.x) >> 8, dz = ((int)a->z - (int)me.z) >> 8;
            if (dx > -9 && dx < 9 && dz > -9 && dz < 9 && !a->alerted && a->state < A_DIE && sees(a->x, a->z, me.x, me.z))
                alert(a);
        }
    }
    if (aimed && aimed->state < A_DIE) {
        int far = aimed_depth >> 8, damage = 0;
        if (knife) {
            if (aimed_depth < 384)
                damage = random_byte() >> 4;
        } else if (far < 4 || random_byte() / 12 >= far) {
            damage = random_byte() / (far < 2 ? 4 : 6);
        }
        if (!aimed->alerted)
            damage *= 2;
        if (damage)
            wound(aimed, damage);
    }
}

/* ---- walls made ready ---------------------------------------------------------------------------------------------------
 * A slot: which column it holds (its place in column_at, plus one), a stamp of the last picture that used it, and the
 * column. A slot in use in this picture is never taken; there are more slots than columns of the view. They lie in a
 * block of their own and in what this floor, its sounds and its song leave of the memory kept for them. */
#define SLOT_BYTES 388
#define SLOTS_MAX (WALLS_MAX * 32)
static u8 *slot_at[SLOTS_MAX];
static u8 *slots;               /* the block of their own */
static u32 slots_bytes, floor_bytes;
static u16 slot_count, slot_hand;
static u32 wide[16];
static u32 columns_made;

u8 *make_column(u32 at)
{
    u8 *slot;
    at >>= 2;
    do {
        slot = slot_at[slot_hand];
        if (++slot_hand == slot_count)
            slot_hand = 0;
    } while (*(u16 *)slot && slot[3] == cast_stamp);
    if (*(u16 *)slot)
        column_at[*(u16 *)slot - 1] = 0;
    *(u16 *)slot = at + 1;
    slot += 4;
    column_at[at] = slot;
    expand_column(walls + (at << 5), slot, wide);
    columns_made++;
    return slot;
}

static const u8 *wall_column(int page, int u)
{
    u32 at = page << 5 | u;
    u8 *ready = column_at[at] ? column_at[at] : make_column(at << 2);
    ready[-1] = cast_stamp;
    return ready;
}

static void add_slots(u8 *from, u32 bytes)
{
    u8 *at = (u8 *)(((u32)from + 3) & ~3UL), *end = from + bytes;
    for (; at + SLOT_BYTES <= end && slot_count < wall_pages * 32 && slot_count < SLOTS_MAX; at += SLOT_BYTES) {
        *(u16 *)at = 0;
        slot_at[slot_count++] = at;
    }
}

/* Nothing is ready, and the memory for it is looked up anew: after a floor or a song was read. */
static void forget_columns(void)
{
    u8 *spare;
    u32 bytes;
    int n;
    memset(column_at, 0, sizeof column_at);
    slot_count = slot_hand = 0;
    add_slots(slots, slots_bytes);
    add_slots(floor_file + floor_bytes, FLOOR_ROOM - floor_bytes);
    for (n = 0; (spare = sound_spare(n, &bytes)); n++)
        add_slots(spare, bytes);
    if (slot_count < COLUMNS + 16)
        fail("not enough memory for this floor");
}

/* ---- walls that move -------------------------------------------------------------------------------------------------- */
static u16 secrets[512];
static u16 secret_count;
static struct {
    u8 on, x, z, kind;
    s8 dx, dz;
    u8 tiles;
    u16 gone;                   /* 256 to the tile */
} push;

static void push_wall(int x, int z, int dx, int dz)
{
    int i, at = z << 6 | x, next = (z + dz) << 6 | (x + dx), after = (z + 2 * dz) << 6 | (x + 2 * dx);
    if (push.on)
        return;
    for (i = 0; i < secret_count && secrets[i] != at; i++)
        ;
    if (i == secret_count)
        return;
    if (map_ram[next] || someone_at(x + dx, z + dz, 0)) {
        play(SND_NOWAY, 1);
        return;
    }
    secrets[i] = 0xffff;
    push.on = 1;
    push.x = x;
    push.z = z;
    push.dx = dx;
    push.dz = dz;
    push.kind = map_ram[at];
    push.tiles = x + 2 * dx >= 0 && x + 2 * dx < 64 && z + 2 * dz >= 0 && z + 2 * dz < 64 && !map_ram[after]
        && !someone_at(x + 2 * dx, z + 2 * dz, 0) ? 2 : 1;
    push.gone = 0;
    map_ram[at] = 66;
    map_ram[next] = 66;
    stats.secrets++;
    play(SND_PUSHWALL, 1);
}

static void move_wall(int dt)
{
    int before, after;
    if (!push.on)
        return;
    before = push.gone >> 8;
    push.gone += 3 * dt;
    after = push.gone >> 8;
    if (after != before) {
        int x = push.x + before * push.dx, z = push.z + before * push.dz;
        map_ram[z << 6 | x] = 0;
        if (after >= push.tiles) {
            x = push.x + push.tiles * push.dx;
            z = push.z + push.tiles * push.dz;
            map_ram[z << 6 | x] = push.kind;
            push.on = 0;
        } else {
            x = push.x + (after + 1) * push.dx;
            z = push.z + (after + 1) * push.dz;
            map_ram[z << 6 | x] = 66;
        }
    }
}

/* The moving wall is not in the map the caster walks: its square is cut into the columns afterwards. */
static void draw_moving_wall(void)
{
    s32 x0 = (s32)push.x * 256 + push.dx * (s32)push.gone, z0 = (s32)push.z * 256 + push.dz * (s32)push.gone;
    int i;
    for (i = 0; i < COLUMNS; i++) {
        u16 a = (cast_angle + colangle[i]) & 2047;
        s16 cosine = cos_of(a), sinus = sine[a];
        u16 per_x = delta[a], per_z = delta[(a - 512) & 2047];
        s16 near_x = cosine > 0 ? x0 - cast_px : cast_px - (x0 + 256);
        s16 near_z = sinus > 0 ? z0 - cast_pz : cast_pz - (z0 + 256);
        s32 in_x = mul(near_x, per_x) >> 8, out_x = in_x + per_x;
        s32 in_z = mul(near_z, per_z) >> 8, out_z = in_z + per_z;
        s32 in = in_x > in_z ? in_x : in_z, out = out_x < out_z ? out_x : out_z;
        u16 depth, near;
        int u, page;
        if (in >= out || in <= 0 || in > 32000)
            continue;
        depth = (mul(in, colcos[i]) * 2) >> 16;
        if (depth >= zbuf[i])
            continue;
        if (in_x > in_z) {
            s32 hit = cast_pz + (mul(in, sinus) >> 14);
            u = ((hit - z0) >> 3) & 31;
            if (cosine < 0)
                u ^= 31;
            page = walltex[64 + push.kind];
        } else {
            s32 hit = cast_px + (mul(in, cosine) >> 14);
            u = ((hit - x0) >> 3) & 31;
            if (sinus > 0)
                u ^= 31;
            page = walltex[push.kind];
        }
        near = depth >> 2;
        zbuf[i] = depth;
        colh[i] = heightof[near > 6143 ? 6143 : near];
        colptr[i] = wall_column(page, u);
    }
}

/* ---- picking up -------------------------------------------------------------------------------------------------------- */
static void take_weapon(int which)
{
    if (!(me.owned & 1 << which)) {
        me.owned |= 1 << which;
        me.weapon = me.chosen = which;
    }
}

static void pick_up(void)
{
    int x = me.x >> 8, z = me.z >> 8, i;
    u16 here = z << 6 | x;
    for (i = 0; i < thing_count; i++) {
        Thing *t;
        int taken = 1, sound = SND_GETAMMO, empty;
        if (thing_cell[i] != here)
            continue;
        t = &things[i];
        if (!t->gives)
            continue;
        empty = !me.ammo;
        switch (t->gives) {
        case 1: case 2: case 3: case 16:
            if (me.health >= (t->gives == 16 ? 11 : 100)) {
                taken = 0;
                break;
            }
            me.health += t->gives == 1 ? 4 : t->gives == 2 ? 10 : t->gives == 3 ? 25 : 1;
            sound = t->gives == 3 ? SND_HEALTH2 : t->gives == 16 ? SND_SLURPIE : SND_HEALTH1;
            break;
        case 4: case 5:
            if (me.ammo >= 99)
                taken = 0;
            else
                me.ammo += t->gives == 4 ? 8 : 4;
            break;
        case 6: case 15:
            me.ammo += 6;
            take_weapon(t->gives == 6 ? 2 : 3);
            sound = t->gives == 6 ? SND_GETMACHINE : SND_GETGATLING;
            break;
        case 7: add_score(100); sound = SND_BONUS1; stats.treasure++; break;
        case 8: add_score(500); sound = SND_BONUS2; stats.treasure++; break;
        case 9: add_score(1000); sound = SND_BONUS3; stats.treasure++; break;
        case 10: add_score(5000); sound = SND_BONUS4; stats.treasure++; break;
        case 11: me.health = 100; me.ammo += 25; me.lives++; sound = SND_BONUS1UP; stats.treasure++; break;
        case 12: me.keys |= 1; sound = SND_GETKEY; break;
        case 13: me.keys |= 2; sound = SND_GETKEY; break;
        case 14: leave_as = RESULT_VICTORY; leave_time = 1; sound = SND_YEAH; break;
        default: taken = 0;
        }
        if (me.health > 100)
            me.health = 100;
        if (me.ammo > 99)
            me.ammo = 99;
        if (taken) {
            if (empty && me.ammo && !me.weapon)
                me.weapon = me.chosen;
            t->gives = 0;
            t->x = t->z = 0;
            flash = 6;
            dirty = 1;
            play(sound, 0);
        }
    }
}

/* ---- using ------------------------------------------------------------------------------------------------------------- */
static const u8 *switches;
static u8 switch_count, next_floor, alternate_floor;
static const u8 *alternate_cells;

static void use(void)
{
    s16 c = cos_of(me.angle), s = sin_of(me.angle);
    int ac = c < 0 ? -c : c, as = s < 0 ? -s : s;
    int x = me.x >> 8, z = me.z >> 8, dx = 0, dz = 0, at, i;
    u8 cell;
    if (ac > as)
        dx = c > 0 ? 1 : -1;
    else
        dz = s > 0 ? 1 : -1;
    at = (z + dz) << 6 | (x + dx);
    cell = map_ram[at];
    if (cell & 0x80) {
        int n = cell & 63, lock = doorinfo[4 * n + 3];
        if ((lock == 1 && !(me.keys & 1)) || (lock == 2 && !(me.keys & 2))) {
            play(SND_NOWAY, 1);
        } else if (door_motion[n] == DOOR_OPENING || openness[n] == 256) {
            if (!someone_at(x + dx, z + dz, 0)) {
                door_motion[n] = DOOR_CLOSING;
                play(SND_DOOR_CLOSE, 1);
            }
        } else {
            open_door(n);
        }
        return;
    }
    if (!cell || cell >= 64)
        return;
    /* the elevator's switch is on the walls that face east and west */
    for (i = 0; i < switch_count; i++)
        if (be16(switches + 4 * i) == at && dx && !leave_time) {
            int here = z << 6 | x;
            map_ram[at] = switches[4 * i + 2];
            leave_as = alternate_cells[here >> 3] & 1 << (here & 7) && alternate_floor != 255 ? RESULT_SECRET : RESULT_EXIT;
            leave_time = 60;
            play(SND_LEVELDONE, 0);
            return;
        }
    push_wall(x + dx, z + dz, dx, dz);
}

/* ---- the status bar ------------------------------------------------------------------------------------------------------ */
static void number(u32 value, int places, int right)
{
    int i;
    for (i = 0; i < places; i++) {
        u32 high = value / 10;
        int glyph = i && !value ? 0 : 1 + (value - high * 10);
        paste_bar(digits + glyph * 64, 1, 16, right - 1 - i, 16);
        value = high;
    }
}

static u32 last_score;
static s16 last_health, last_ammo, last_lives, last_keys, last_weapon, last_floor, shown_face;
static u16 face_time;
static u8 face_look;

static void draw_status(void)
{
    int face = me.health == 0 ? 21 : (100 - me.health) / 16 * 3 + face_look;
    if (me.score != last_score)
        number(last_score = me.score, 6, 12);
    if (me.health != last_health)
        number(last_health = me.health, 3, 24);
    if (me.ammo != last_ammo)
        number(last_ammo = me.ammo, 3, 29);
    if (me.lives != last_lives)
        number(last_lives = me.lives, 1, 15);
    if (!show_rate && last_floor != me.floor % 10) {
        last_floor = me.floor % 10;
        number(last_floor + 1, 2, 4);
    }
    if (me.keys != last_keys) {
        last_keys = me.keys;
        paste_bar(keys_art + (me.keys & 1 ? 64 : 0), 1, 16, 30, 4);
        paste_bar(keys_art + (me.keys & 2 ? 128 : 0), 1, 16, 30, 20);
    }
    if (me.weapon != last_weapon) {
        last_weapon = me.weapon;
        video_gun_colours((const u16 *)(gun_table + me.weapon * 36));
        paste_bar(weapon_icons + me.weapon * 576, 6, 24, 32, 8);
    }
    if (face != shown_face) {
        shown_face = face;
        paste_bar(faces + face * 384, 3, 32, 17, 4);
    }
    dirty = 0;
}

static void draw_status_all(void)
{
    set_bar(part(common, C_BAR));
    last_score = 0xffffffff;
    last_health = last_ammo = last_lives = last_keys = last_weapon = last_floor = shown_face = -1;
    draw_status();
}

/* ---- drawing the things -------------------------------------------------------------------------------------------------- */
typedef struct {
    u16 depth;
    s16 left, width;            /* in columns */
    u16 height;                 /* in rows */
    const u8 *picture;
    Actor *actor;
} Shape;
#define SHAPES 48
static Shape shapes[SHAPES];
static u8 order[SHAPES];
static u8 shape_count;

/* Notes a picture standing at a place, if it is in front and on the screen. */
static void project(u16 x, u16 z, u16 page, Actor *actor, s16 cosine, s16 sinus)
{
    s16 dx = x - (u16)me.x, dz = z - (u16)me.z;
    s32 depth = (mul(dx, cosine) + mul(dz, sinus)) >> 14;
    s32 side, column;
    u16 height, width, at;
    Shape *s;
    if (depth < 100 || depth > 24000 || page < wall_pages || page - wall_pages >= picture_count)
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
    s->picture = pictures + be32(pictures + 4 * (page - wall_pages));
    s->actor = actor;
    while (at && shapes[order[at - 1]].depth < depth) {
        order[at] = order[at - 1];
        at--;
    }
    order[at] = shape_count - 1;
}

static u16 page_of(const Actor *a)
{
    const u16 *f = kind_frames + a->kind * KIND_PICTURES;
    const Facts *k = &facts[a->kind];
    int view, to, ax, az, n;
    s16 dx, dz;
    switch (a->state) {
    case A_DEAD: return f[48 + k->dying - 1];
    case A_DIE:
        n = div16(a->timer, k->die_time);
        return f[48 + (n >= k->dying ? k->dying - 1 : n)];
    case A_PAIN: return f[40 + (k->pain > 1 && (a->health & 1))];
    case A_SHOOT:
        n = div16(a->timer, k->shoot_time);
        return f[42 + (n >= k->attacks ? k->attacks - 1 : n)];
    }
    /* which of eight sides is turned to the player */
    dx = me.x - a->x;
    dz = me.z - a->z;
    ax = dx < 0 ? -dx : dx;
    az = dz < 0 ? -dz : dz;
    if (ax > 2 * az)
        to = dx > 0 ? 0 : 8;
    else if (az > 2 * ax)
        to = dz > 0 ? 4 : 12;
    else
        to = dz > 0 ? (dx > 0 ? 2 : 6) : (dx > 0 ? 14 : 10);
    view = ((a->face - to + 17) >> 1) & 7;
    return f[(a->moving ? 8 + ((a->walked >> 6) & 3) * 8 : 0) + view];
}

static const u8 no_texels[32];

static void draw_shape(u8 *screen, const Shape *s)
{
    const u8 *cut = s->picture, *ends = cut + 4;
    int from = cut[0], to = cut[1], over = cut[2], tall = cut[3] - cut[2];
    const u8 *texels = ends + 2 * (to - from) - over;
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
            if (u < from || u >= to)
                continue;
            u -= from;
            if (ends[2 * u + 1] <= ends[2 * u])
                continue;
            part[h] = texels + mul(u, tall);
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

static void gather_things(void)
{
    const u8 *seen = map_ram + 4096;
    u8 stamp = cast_stamp;
    s16 cosine = cos_of(me.angle), sinus = sin_of(me.angle);
    static u16 found[THINGS_MAX];
    int i, n;
    shape_count = 0;
    n = find_seen(thing_cell, thing_count, seen, stamp, found);
    for (i = 0; i < n; i++) {
        const Thing *t = &things[found[i]];
        if (t->x)
            project(t->x << 8 | 128, t->z << 8 | 128, t->page, 0, cosine, sinus);
    }
    n = find_seen(actor_cell, actor_count, seen, stamp, found);
    for (i = 0; i < n; i++) {
        Actor *a = &actors[found[i]];
        project(a->x, a->z, page_of(a), a, cosine, sinus);
    }
    for (i = 0; i < FLIGHTS; i++) {
        const Flight *f = &flights[i];
        if (f->kind && seen[(f->z >> 8) << 6 | (f->x >> 8)] == stamp)
            project(f->x, f->z, shot_pages[f->kind - 1], 0, cosine, sinus);
    }
}

static void paint_things(u8 *screen)
{
    int i;
    aimed = 0;
    for (i = 0; i < shape_count; i++) {
        const Shape *s = &shapes[order[i]];
        draw_shape(screen, s);
        if (s->actor && s->actor->state < A_DIE) {
            /* nearer ones come later and take its place */
            int middle = s->left + s->width / 2;
            if (middle - s->width / 4 <= COLUMNS / 2 + 1 && middle + s->width / 4 >= COLUMNS / 2 - 1 && zbuf[COLUMNS / 2] >= s->depth) {
                aimed = s->actor;
                aimed_depth = s->depth;
            }
        }
    }
}

/* ---- scalers ------------------------------------------------------------------------------------------------------------- */
#define SCALER_ROOM 106000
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
        if (or_in || run >= 2) {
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

static void build_scalers(void)
{
    const u16 *heights = (const u16 *)part(common, C_HEIGHTS);
    u16 *room = memory(SCALER_ROOM, MEMF_ANY), *code = room;
    int i;
    for (i = 0; i < HEIGHT_COUNT; i++) {
        scalers[i].move = code;
        code = emit_rows(code, heights[i], 0);
        scalers[i].or_in = code;
        code = emit_rows(code, heights[i], 1);
    }
    if (code > room + SCALER_ROOM / 2)
        fail("the scalers have no room");
}

/* ---- loading -------------------------------------------------------------------------------------------------------------- */
void game_data(void)
{
    int i, p;
    common = load_file("common.dat", MEMF_ANY);
    sine = (const s16 *)part(common, C_SIN);
    delta = (const u16 *)part(common, C_DELTA);
    colangle = (const s16 *)part(common, C_COLANGLE);
    colcos = (const u16 *)part(common, C_COLCOS);
    heightof = part(common, C_HEIGHTOF);
    font = part(common, C_FONT);
    title_palette = (const u16 *)part(common, C_TITLEPAL);
    digits = part(common, C_DIGITS);
    faces = part(common, C_FACES);
    keys_art = part(common, C_KEYS);
    weapon_icons = part(common, C_WEAPONICONS);
    gun_table = part(common, C_GUNS);
    for (i = 0; i < 256; i++) {
        int left = i >> 4, right = i & 15;
        u32 planes = 0;
        for (p = 0; p < 4; p++)
            planes = planes << 8 | ((left >> p & 1) ? 0xf0 : 0) | ((right >> p & 1) ? 0x0f : 0);
        pairtab[i].planes = planes;
        pairtab[i].keep = (left ? 0 : 0xf0) | (right ? 0 : 0x0f);
        if (left == right)
            wide[left] = planes;
    }
    video_open((const u16 *)part(common, C_BARPAL));
    gun_sprites = load_file("guns.dat", MEMF_CHIP);
    sound_open(part(common, C_SOUNDTABLE));
    floor_file = memory(FLOOR_ROOM, MEMF_ANY);
    build_scalers();
}

/* As many ready columns as there is memory for, with some left to the system. There may be none: then a floor makes do
 * with what it leaves of its own memory. */
void game_memory(void)
{
    u32 size;
    for (size = 800UL * SLOT_BYTES; size; size -= 16 * SLOT_BYTES)
        if (memory_free(MEMF_ANY) >= size + 40960 && (slots = memory_if(size, MEMF_ANY))) {
            slots_bytes = size;
            return;
        }
}

static u16 head_u16(const u8 *head, int at) { return be16(head + at); }

static const u8 *head;

void load_floor(u8 number_)
{
    char name[] = "floor00.dat";
    if (number_ >= FLOOR_COUNT)
        fail("no such floor");
    name[5] = '0' + number_ / 10;
    name[6] = '0' + number_ % 10;
    floor_bytes = load_all(name, floor_file, FLOOR_ROOM);
    head = part(floor_file, F_HEAD);
    walls = part(floor_file, F_WALLS);
    pictures = part(floor_file, F_PICS);
    look = part(floor_file, F_LOOK);
    wall_pages = head_u16(head, 10);
    picture_count = head_u16(head, 8) - wall_pages;
    sound_floor(part(floor_file, F_SOUNDS));
    video_look((const u16 *)look);
    me.floor = number_;
}

/* ---- beginning --------------------------------------------------------------------------------------------------------- */
void start_floor(void)
{
    const u8 *a;
    int i, count;
    memcpy(map_ram, part(floor_file, F_MAP), 4096);
    memset(map_ram + 4096, 0, 4096);
    mapmem = map_ram;
    cast_stamp = 0;
    memset(openness, 0, sizeof openness);
    memset(door_motion, 0, sizeof door_motion);
    memset(door_time, 0, sizeof door_time);
    walltex = part(floor_file, F_WALLTEX);
    doorinfo = part(floor_file, F_DOORS);
    doortex = part(floor_file, F_DOORTEX);
    turns = part(floor_file, F_TURNS);
    facts = (const Facts *)part(floor_file, F_FACTS);
    kind_frames = (const u16 *)part(floor_file, F_FRAMES);
    switches = part(floor_file, F_SWITCHES);
    alternate_cells = part(floor_file, F_ALTERNATE);
    door_count = head_u16(head, 0);
    switch_count = head[27];
    secret_count = head_u16(head, 28);
    if (secret_count > 512)
        secret_count = 512;
    memcpy(secrets, part(floor_file, F_SECRETS), 2 * secret_count);
    jamb_ns = head[20];
    jamb_ew = head[21];
    next_floor = head[24];
    alternate_floor = head[25];
    for (i = 0; i < 3; i++) {
        drop_pages[i] = head_u16(head, 32 + 2 * i);
        shot_pages[i] = head_u16(head, 38 + 2 * i);
    }
    thing_count = head_u16(head, 2);
    if (thing_count > THINGS_MAX)
        thing_count = THINGS_MAX;
    memcpy(things, part(floor_file, F_THINGS), mul(thing_count, sizeof(Thing)));
    for (i = 0; i < thing_count; i++)
        thing_cell[i] = things[i].z << 6 | things[i].x;
    a = part(floor_file, F_ACTORS);
    count = head_u16(head, 4);
    actor_count = 0;
    for (i = 0; i < count && actor_count < ACTORS_MAX; i++, a += 6) {
        Actor *m = &actors[actor_count];
        if (a[5] > difficulty)
            continue;
        memset(m, 0, sizeof *m);
        m->x = a[0] << 8 | 128;
        m->z = a[1] << 8 | 128;
        m->tile_x = a[0];
        m->tile_z = a[1];
        m->kind = a[2];
        m->face = a[3];
        m->state = a[4] ? A_PATROL : A_STAND;
        m->health = facts[a[2]].health[difficulty];
        actor_cell[actor_count] = CELL(m);
        actor_count++;
    }
    memset(flights, 0, sizeof flights);
    push.on = 0;
    aimed = 0;
    stats.kills = stats.secrets = stats.treasure = 0;
    stats.enemies = actor_count;
    stats.secrets_all = secret_count;
    stats.treasure_all = head_u16(head, 30);
    stats.time = 0;
    me.x = head_u16(head, 12);
    me.z = head_u16(head, 14);
    me.angle = head_u16(head, 16);
    me.keys = 0;
    dead_time = leave_time = victory_time = flash = hurt_flash = 0;
    dirty = 1;
}

static void equip(void)
{
    me.health = 100;
    me.ammo = 8;
    me.weapon = me.chosen = 1;
    me.owned = 3;
    me.keys = 0;
}

void new_game(u8 skill, u8 floor_number)
{
    difficulty = skill;
    me.lives = 3;
    me.score = 0;
    me.extra = 40000;
    me.floor = floor_number;
    equip();
}

int floor_after(int result)
{
    return result == RESULT_SECRET ? alternate_floor : result == RESULT_EXIT ? next_floor : 255;
}

/* ---- input ------------------------------------------------------------------------------------------------------------- */
enum { K_1 = 0x01, K_W = 0x11, K_A = 0x20, K_S = 0x21, K_D = 0x22, K_SPACE = 0x40, K_ESC = 0x45, K_UP = 0x4c, K_DOWN = 0x4d,
       K_RIGHT = 0x4e, K_LEFT = 0x4f, K_F1 = 0x50, K_F2 = 0x51, K_LSHIFT = 0x60, K_RSHIFT = 0x61, K_CTRL = 0x63,
       K_LALT = 0x64 };

static u8 mouse_x, mouse_y, use_held;

/* Tries a move; each direction on its own, so one slides along walls. */
#define RULES_BLOCKED
#include "../../m68k/rules.h"

static int controls(int dt)
{
    u16 stick = JOY1DAT, mouse = JOY0DAT;
    u8 mx = mouse, my = mouse >> 8;
    int forward = 0, turn = 0, strafe = 0, fire = 0, want_use = 0, run, i;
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
    if (keys[K_CTRL] || !(CIAA_PRA & 0x80) || !(CIAA_PRA & 0x40))
        fire = 1;
    if (keys[K_SPACE] || !(POTGOR & 0x4000) || !(POTGOR & 0x0400))
        want_use = 1;
    for (i = 0; i < 4; i++)
        if (pressed[K_1 + i]) {
            pressed[K_1 + i] = 0;
            if (me.owned & 1 << i && (i == 0 || me.ammo))
                me.weapon = me.chosen = i, dirty = 1;
        }
    if (dead_time || leave_time)
        return 0;
    me.angle = (me.angle + moved_x * 2 + turn * (run ? 24 : 14) * dt) & 2047;
    /* the mouse walks only while neither keys nor joystick move: a small slip of it must not undo them */
    if (!forward && !turn && !strafe) {
        if (moved_y < -2)
            forward = 1;
        if (moved_y > 2)
            forward = -1;
    }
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

/* ---- the gun -------------------------------------------------------------------------------------------------------------
 * Four tics of fiftieths to a frame. The knife and the pistol strike in the third; the machine gun goes round its
 * last three while the trigger is held, the chaingun strikes in two of them. */
static u8 fire_time, fire_held, gun_frame, struck;

static void work_gun(int fire, int dt)
{
    if (fire_time) {
        int frame;
        fire_time += dt;
        frame = 1 + (fire_time - 1) / 4;
        if (frame > 4)
            frame = 5;
        if (frame >= 3 && !(struck & 1)) {
            struck |= 1;
            if (me.ammo || !me.weapon)
                attack();
        }
        if (me.weapon == 3 && frame >= 4 && !(struck & 2)) {
            struck |= 2;
            if (me.ammo)
                attack();
        }
        if (frame > 4) {
            if (fire && me.weapon >= 2 && me.ammo) {
                fire_time = 5;          /* the second frame again */
                frame = 2;
            } else {
                fire_time = 0;
                frame = 0;
                if (!me.ammo && me.weapon)
                    me.weapon = 0, dirty = 1;
            }
            struck = 0;
        }
        gun_frame = frame;
    } else if (fire && (!fire_held || me.weapon >= 2)) {
        if (me.ammo || !me.weapon) {
            fire_time = 1;
            struck = 0;
            gun_frame = 1;
        }
        if (!aimed && !fire_held)
            use();      /* a joystick has one button */
    }
    fire_held = fire;
}

/* ---- the picture ----------------------------------------------------------------------------------------------------------- */
static void draw_frame(void)
{
    u8 *screen = next_view();
    clear_view(screen);         /* the blitter works while the rays are cast */
    if (!++cast_stamp) {
        memset(map_ram + 4096, 0, 4096);
        cast_stamp = 1;
    }
    cast_px = me.x;
    cast_pz = me.z;
    cast_angle = me.angle;
    cast_all();
    if (push.on)
        draw_moving_wall();
    blit_wait();
    draw_walls(screen);
    gather_things();
    paint_things(screen);
    if (dead_time) {
        video_gun(0, 0);
    } else {
        const u8 *gun = gun_table + me.weapon * 36;
        u16 bytes = be16(gun + 30);
        video_gun(gun_sprites + be32(gun + 32) + mul(gun_frame, bytes * 8), bytes);
    }
    ready_view(screen);
}

static u16 bench_pictures, bench_length;
static u32 bench_start, bench_took;
/* ---- a step ------------------------------------------------------------------------------------------------------------------ */
static u32 last_frames, rate_frames;
static u16 rate_pictures;

void game_entered(void)
{
    mouse_x = JOY0DAT;
    mouse_y = JOY0DAT >> 8;
    memset((void *)pressed, 0, sizeof pressed);
    fire_held = use_held = 1;
    draw_status_all();
    start_song(head[26], 2);
    forget_columns();
    show_game();
    draw_frame();
    last_frames = rate_frames = frames;
    rate_pictures = 0;
}

void game_left(void)
{
    video_gun(0, 0);
    fire_time = gun_frame = 0;
    bench = 0;
    full_clear();
}

static void bench_start_run(int pictures)
{
    start_floor();
    bench = 1;
    bench_length = pictures;
    bench_pictures = 0;
    columns_made = 0;
    bench_start = frames;
}

static u32 div_long(u32 a, u32 b) { return b ? a / b : 0; }

static char *put(char *at, const char *text)
{
    while (*text)
        *at++ = *text++;
    return at;
}

/* a number with `decimals` of its digits after the point */
static char *put_number(char *at, u32 value, int decimals)
{
    char digits_[12];
    int n = 0;
    do {
        digits_[n++] = '0' + value % 10;
        value /= 10;
    } while (value || n <= decimals);
    while (n) {
        *at++ = digits_[--n];
        if (decimals && n == decimals)
            *at++ = '.';
    }
    return at;
}

/* The floors from `first` to `last`: pictures a second while turning where the floor begins. */
void bench_run(int first, int last, int pictures)
{
    char *text = memory(80 * FLOOR_COUNT + 128, MEMF_ANY), *at = text;
    int n;
    at = put(at, "memory left ");
    at = put_number(at, memory_free(MEMF_CHIP), 0);
    at = put(at, " chip, ");
    at = put_number(at, memory_free(4), 0);
    at = put(at, " other; ready columns in a block of their own ");
    at = put_number(at, div_long(slots_bytes, SLOT_BYTES), 0);
    at = put(at, "\n");
    for (n = first; n <= last && n < FLOOR_COUNT; n++) {
        load_floor(n);
        start_floor();
        game_entered();
        bench_start_run(pictures);
        while (bench)
            game_frame();
        at = put(at, "floor ");
        at = put_number(at, n, 0);
        at = put(at, ": ");
        at = put_number(at, div_long((u32)pictures * 5000, bench_took), 2);
        at = put(at, " pictures a second, columns made ");
        at = put_number(at, columns_made, 0);
        at = put(at, ", room for ");
        at = put_number(at, slot_count, 0);
        at = put(at, " of ");
        at = put_number(at, wall_pages * 32, 0);
        at = put(at, "\n");
        game_left();
        save_text("bench.txt", text, at - text);
    }
}

int game_frame(void)
{
    u32 now = frames;
    int dt = now - last_frames, fire, i;
    last_frames = now;
    if (dt > 8)
        dt = 8;
    if (dt < 1)
        dt = 1;
    step_count++;

    if (pressed[K_ESC]) {
        pressed[K_ESC] = 0;
        return RESULT_MENU;
    }
    if (pressed[K_F1]) {
        pressed[K_F1] = 0;
        show_rate = !show_rate;
        last_floor = -1;
        dirty = 1;
    }
    if (pressed[K_F2]) {
        pressed[K_F2] = 0;
        bench_start_run(256);
    }
    fire = controls(dt);
    if (bench) {
        /* a fixed angle for each picture, so that every run draws the same */
        me.angle = (head_u16(head, 16) + bench_pictures * 16) & 2047;
        dt = 1;
        fire = 0;
    }
    if (!dead_time && !leave_time)
        work_gun(fire, dt);
    stats.time += dt;
    move_doors(dt);
    move_wall(dt);
    {
        Actor *a = actors;
        for (i = 0; i < ACTOR_COUNT; i++, a++) {
            u8 moved = a->moving;
            /* those who stand and have noticed nothing look round in turn, a quarter of them for each picture */
            if (a->state == A_DEAD || (a->state == A_STAND && ((step_count ^ i) & 3)))
                continue;
            think(a, dt);
            if (moved | a->moving)
                actor_cell[i] = CELL(a);
        }
    }
    fly(dt);
    {
        /* what lies on a tile is looked for on coming to it, and now and then while standing there */
        static u16 last_tile;
        u16 tile = (me.z >> 8) << 6 | (me.x >> 8);
        if (tile != last_tile || !(step_count & 15))
            pick_up();
        last_tile = tile;
    }
    face_time += dt;
    if (face_time > 40) {
        face_time = random_byte() & 31;
        face_look = random_byte() % 3;
        dirty = 1;
    }
    if (dead_time) {
        hurt_flash = 10;
        if (dead_time <= dt) {
            if (!me.lives)
                return RESULT_DEAD;
            me.lives--;
            equip();
            start_floor();
            fire_time = gun_frame = 0;
            draw_status_all();
        } else {
            dead_time -= dt;
        }
    }
    if (leave_time) {
        if (leave_time <= dt)
            return leave_as;
        leave_time -= dt;
    }
    if (victory_time) {
        if (victory_time <= dt)
            return RESULT_VICTORY;
        victory_time -= dt;
    }
    border(hurt_flash ? 0x0b00 : flash ? 0x0dd5 : ((const u16 *)look)[15]);
    hurt_flash = hurt_flash > dt ? hurt_flash - dt : 0;
    flash = flash > dt ? flash - dt : 0;
    if (dirty)
        draw_status();

    draw_frame();

    rate_pictures++;
    if (frames - rate_frames >= 50) {
        if (show_rate)
            number(rate_pictures * 50UL / (frames - rate_frames), 2, 4);
        rate_frames = frames;
        rate_pictures = 0;
    }
    if (bench && ++bench_pictures == bench_length) {
        bench_took = frames - bench_start;
        bench = 0;
        me.angle = head_u16(head, 16);
        me.score = div_long(bench_length * 5000UL, bench_took);   /* pictures a second in hundredths, in the score */
        dirty = 1;
    }
    return RESULT_NONE;
}

/* For testing from outside (argument `log`): where the program's things lie, as hexadecimal numbers. */
void game_log(void)
{
    static const char *const names[] = { "me", "map", "actors", "stats", "openness", "things", "actor_count" };
    const void *at[] = { &me, map_ram, actors, &stats, openness, things, &actor_count };
    static char text[256];
    char *out = text;
    int i, k;
    for (i = 0; i < 7; i++) {
        out = put(out, names[i]);
        *out++ = ' ';
        for (k = 28; k >= 0; k -= 4)
            *out++ = "0123456789abcdef"[(u32)at[i] >> k & 15];
        *out++ = '\n';
    }
    save_text("bevywolf.log", text, out - text);
}
