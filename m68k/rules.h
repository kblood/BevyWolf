/* The rules the Amiga builds (a500/, a1200/) share: doors, sight and walking, in whole numbers.
 *
 * Included one part at a time, each where the part belongs in the including program:
 *     #define RULES_DOORS
 *     #include "../../m68k/rules.h"
 * The program provides the types Actor (x, z, tile_x, tile_z, face, state, moving, walked), the arrays actors, map_ram,
 * openness, door_motion, door_time, doorinfo, the player `me` (x, z), ACTOR_COUNT, DOOR_COUNT, play() and the sounds. */
#ifndef DOOR_LOCKED
/* whether an enemy may not open this door */
#define DOOR_LOCKED(n) 0
#endif

#ifdef RULES_RANDOM
#undef RULES_RANDOM
static u8 random_byte(void)
{
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed >> 11;
}
#endif

#ifdef RULES_DOORS
#undef RULES_DOORS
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
#endif

#ifdef RULES_WALKING
#undef RULES_WALKING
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
                if (DOOR_LOCKED(c & 63))
                    continue;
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
#endif

#ifdef RULES_BLOCKED
#undef RULES_BLOCKED
/* Tries a move; each direction on its own, so one slides along walls. */
static int blocked_at(s32 x, s32 z)
{
    const int r = 72;
    return closed((x - r) >> 8, (z - r) >> 8) || closed((x + r) >> 8, (z - r) >> 8) || closed((x - r) >> 8, (z + r) >> 8)
        || closed((x + r) >> 8, (z + r) >> 8) || someone_at(x >> 8, z >> 8, 0);
}
#endif
