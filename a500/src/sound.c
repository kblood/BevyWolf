/* Sound: the game's samples on two of Paula's channels, and its songs played with a looped wave for every instrument
 * (two voices beside the sounds, four in the menus). In memory are the sounds of the player and of things, those of
 * the enemies on this floor, and one song with its instruments. */
#include "game.h"

u8 sound_on = 1, music_on = 1;

static u8 *samples;                     /* chip: what stays, then what came with the floor */
static const u8 *table;                 /* place in the file, words, period */
static u32 place[SOUND_COUNT];          /* where a sound lies in chip memory, 0: it is not here */
static u8 *silence;                     /* chip */
static volatile u8 playing[2];
static u32 samples_used;
static u32 song_used, instruments_used;

static u32 song_at[SONGS + 1];
static u8 *instruments;                 /* chip */
static u8 *song;
static volatile int song_length;
static int position, wait_ticks, voice_count, current = -1;

typedef struct {
    const u8 *instrument;
    const u8 *wave;             /* to begin at the next vertical blank, when Paula has noticed the channel is off */
    u16 length, period;
    u16 age;
    u8 volume, released, level;
} Voice;
static Voice voices[4];
static const u8 channel_of[4] = { 2, 3, 0, 1 };

void sound_open(const u8 *sound_table)
{
    u32 head;
    int i;
    table = sound_table;
    silence = memory(8, MEMF_CHIP);
    instruments = memory((u32)SONG_INSTRUMENTS * INSTRUMENT_BYTES, MEMF_CHIP);
    song = memory(SONG_ROOM, MEMF_ANY);
    load_part("music.dat", 0, &head, 4);
    if (head >> 16 != SONGS)
        fail("music.dat is of another version");
    load_part("music.dat", 4, song_at, sizeof song_at);
    samples = memory(SOUNDS_RESIDENT + SOUNDS_FLOOR, MEMF_CHIP);
    load_part("sounds.dat", 0, samples, SOUNDS_RESIDENT);
    for (i = 0; i < SOUND_COUNT; i++)
        if (be32(table + 8 * i) < SOUNDS_RESIDENT)
            place[i] = (u32)samples + be32(table + 8 * i);
}

static void hush(void)
{
    DMACON = 0x0003;
    playing[0] = playing[1] = 0;
}

void sound_close(void)
{
    if (samples) {
        stop_song();
        hush();
    }
    samples = 0;
}

void sound_floor(const u8 *list)
{
    u8 *to = samples + SOUNDS_RESIDENT;
    int i;
    hush();
    for (i = 0; i < SOUND_COUNT; i++)
        if (be32(table + 8 * i) >= SOUNDS_RESIDENT)
            place[i] = 0;
    for (; *list != 255; list++) {
        const u8 *t = table + 8 * *list;
        u32 bytes = 2UL * be16(t + 4);
        if (!bytes)
            continue;
        load_part("sounds.dat", be32(t), to, bytes);
        place[*list] = (u32)to;
        to += bytes;
    }
    samples_used = to - samples;
}

/* What this floor's sounds and song leave of the memory kept for them; 0: there are no more places. */
u8 *sound_spare(int n, u32 *bytes)
{
    switch (n) {
    case 0:
        *bytes = SOUNDS_RESIDENT + SOUNDS_FLOOR - samples_used;
        return samples + samples_used;
    case 1:
        *bytes = (u32)SONG_INSTRUMENTS * INSTRUMENT_BYTES - instruments_used;
        return instruments + instruments_used;
    case 2:
        *bytes = SONG_ROOM - song_used;
        return song + song_used;
    }
    return 0;
}

void play(int sound, int channel)
{
    const u8 *t = table + 8 * sound;
    u16 words = be16(t + 4);
    if (!sound_on || !words || !place[sound])
        return;
    playing[channel] = 0;
    DMACON = 1 << channel;
    wait_lines(2);
    REG32(AUD(channel)) = place[sound];
    REG16(AUD(channel) + 4) = words;
    REG16(AUD(channel) + 6) = be16(t + 6);
    REG16(AUD(channel) + 8) = 64;
    DMACON = 0x8000 | 1 << channel;
    playing[channel] = 2;
}

void stop_song(void)
{
    int v;
    song_length = 0;
    current = -1;
    for (v = 0; v < voice_count; v++) {
        REG16(AUD(channel_of[v]) + 8) = 0;
        DMACON = 1 << channel_of[v];
    }
    memset(voices, 0, sizeof voices);
    voice_count = 0;
}

/* Reads a song and the instruments it uses, and numbers those anew. */
void start_song(int number, int count)
{
    static u8 here[1024];
    u32 length, base = song_at[SONGS];
    u8 *r;
    int used = 0;
    if (number == current && count == voice_count)
        return;
    stop_song();
    song_used = instruments_used = 0;
    if (!music_on || number >= SONGS)
        return;
    length = song_at[number + 1] - song_at[number];
    if (length < 16 || length > SONG_ROOM)
        return;
    load_part("music.dat", song_at[number], song, length);
    memset(here, 0, sizeof here);
    for (r = song; r < song + length; r += 8) {
        u16 wave = be16(r + 6);
        int n = wave & 1023;
        if (r[2] == 255 || !r[3])
            continue;
        if (!here[n]) {
            if (used == SONG_INSTRUMENTS)
                return;
            load_part("music.dat", base + (u32)n * INSTRUMENT_BYTES, instruments + (u32)used * INSTRUMENT_BYTES, INSTRUMENT_BYTES);
            here[n] = ++used;
        }
        *(u16 *)(r + 6) = (wave & ~1023) | (here[n] - 1);
    }
    song_used = length;
    instruments_used = (u32)used * INSTRUMENT_BYTES;
    if (count > 2)
        hush();
    position = 0;
    wait_ticks = be16(song);
    voice_count = count;
    current = number;
    song_length = length;
}

static void note(const u8 *record)
{
    static const u16 offset[5] = { 0, 256, 384, 448, 480 };
    int v = record[2], halving;
    u8 volume = record[3];
    u16 wave = be16(record + 6);
    Voice *voice;
    if (v >= voice_count)
        return;
    voice = &voices[v];
    if (!volume) {
        voice->released = 1;
        return;
    }
    halving = wave >> 10;
    voice->instrument = instruments + (u32)mul(wave & 1023, INSTRUMENT_BYTES);
    voice->age = 0;
    voice->volume = volume;
    voice->released = 0;
    voice->wave = voice->instrument + 36 + offset[halving];
    voice->length = 128 >> halving;
    voice->period = be16(record + 4);
    /* Paula takes a new wave only when the old one comes round, but a new period at once: so the channel is stopped
       now and begins again at the next vertical blank, which costs a fiftieth and no waiting */
    DMACON = 1 << channel_of[v];
}

void sound_vblank(void)
{
    int i, v;
    if (!samples)
        return;
    /* a sample that has just begun is followed by silence, so that it plays once */
    for (i = 0; i < 2; i++)
        if (playing[i] && !--playing[i]) {
            REG32(AUD(i)) = (u32)silence;
            REG16(AUD(i) + 4) = 1;
        }
    if (!song_length)
        return;
    for (v = 0; v < voice_count; v++) {
        Voice *voice = &voices[v];
        const u8 *instrument = voice->instrument;
        int level, channel = channel_of[v];
        if (!instrument)
            continue;
        if (voice->wave) {
            REG32(AUD(channel)) = (u32)voice->wave;
            REG16(AUD(channel) + 4) = voice->length;
            REG16(AUD(channel) + 6) = voice->period;
            voice->wave = 0;
            level = mul(instrument[0], voice->volume) >> 6;
            REG16(AUD(channel) + 8) = level;
            DMACON = 0x8000 | 1 << channel;
        } else {
            voice->age++;
            if (voice->released) {
                level = voice->level - instrument[32];
            } else {
                int at = voice->age >> 1;
                level = mul(instrument[at > 31 ? 31 : at], voice->volume) >> 6;
            }
            if (level < 0)
                level = 0;
            REG16(AUD(channel) + 8) = level;
        }
        voice->level = level;
    }
    if (wait_ticks)
        wait_ticks--;
    while (!wait_ticks) {
        const u8 *record = song + position;
        if (record[2] == 255) {
            position = 0;
            wait_ticks = be16(song);
            if (!wait_ticks)
                wait_ticks = 1;
            break;
        }
        note(record);
        position += 8;
        if (position >= song_length)
            position = 0;
        wait_ticks = be16(song + position);
    }
}
