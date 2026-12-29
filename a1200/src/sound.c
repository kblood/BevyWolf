/* Sound: the game's samples on two of Paula's channels, and its songs played with a looped wave for every
 * instrument (two voices beside the sounds, four in the menus). */
#include "game.h"

u8 sound_on = 1, music_on = 1;

static u8 *samples;                     /* chip */
static const u8 *table;                 /* offset, words, period */
static u8 *silence;                     /* chip */
static u8 playing[2];

#define SONGS_MAX 40
static u32 song_at[SONGS_MAX + 1];
static u16 song_count, instrument_count;
static u8 *instruments;                 /* chip */
static u8 *song;
static u32 song_room;
static volatile int song_length;
static int position, wait_ticks, voice_count, current = -1;

#define INSTRUMENT_BYTES 532

typedef struct {
    const u8 *instrument;
    u16 age;
    u8 volume, released, level;
} Voice;
static Voice voices[4];
static const u8 channel_of[4] = { 2, 3, 0, 1 };

void sound_open(void)
{
    static u32 header[SONGS_MAX + 2];
    u32 size, i, largest = 0, bytes;
    samples = load_file("sounds.dat", MEMF_CHIP, &size);
    silence = memory(8, MEMF_CHIP);
    load_part("music.dat", 0, header, sizeof header);
    song_count = header[0] >> 16;
    instrument_count = header[0];
    if (song_count > SONGS_MAX)
        fail("too many songs");
    for (i = 0; i <= song_count; i++)
        song_at[i] = header[1 + i];
    for (i = 0; i < song_count; i++)
        if (song_at[i + 1] - song_at[i] > largest)
            largest = song_at[i + 1] - song_at[i];
    song_room = largest;
    song = memory(largest, MEMF_ANY);
    bytes = (u32)instrument_count * INSTRUMENT_BYTES;
    if (bytes) {
        instruments = memory(bytes, MEMF_CHIP);
        load_part("music.dat", song_at[song_count], instruments, bytes);
    }
}

void sound_common(const u8 *sound_table)
{
    table = sound_table;
}

void sound_close(void)
{
    song_length = 0;
    if (samples)
        DMACON = 0x000f;
    samples = 0;
}

void play(int sound, int channel)
{
    const u8 *t = table + 8 * sound;
    u16 words = be16(t + 4);
    if (!sound_on || !words)
        return;
    DMACON = 1 << channel;
    wait_lines(3);
    REG32(AUD(channel)) = (u32)samples + be32(t);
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
    for (v = 0; v < 4; v++) {
        voices[v].instrument = 0;
        if (v < voice_count) {
            REG16(AUD(channel_of[v]) + 8) = 0;
            DMACON = 1 << channel_of[v];
        }
    }
    voice_count = 0;
}

void start_song(int number, int count)
{
    u32 length;
    if (number == current && count == voice_count)
        return;
    stop_song();
    if (!music_on || number >= song_count || !instrument_count)
        return;
    length = song_at[number + 1] - song_at[number];
    if (length < 16 || length > song_room)
        return;
    load_part("music.dat", song_at[number], song, length);
    position = 0;
    wait_ticks = be16(song);
    voice_count = count;
    current = number;
    song_length = length;
}

static void note(const u8 *record)
{
    int v = record[2], channel;
    u8 volume = record[3];
    u16 period = be16(record + 4), wave = be16(record + 6);
    Voice *voice;
    if (v >= voice_count)
        return;
    voice = &voices[v];
    channel = channel_of[v];
    if (!volume) {
        voice->released = 1;
        return;
    }
    {
        const u8 *instrument = instruments + (u32)(wave & 1023) * INSTRUMENT_BYTES;
        int halving = wave >> 10;
        static const u16 offset[5] = { 0, 256, 384, 448, 480 };
        voice->instrument = instrument;
        voice->age = 0;
        voice->volume = volume;
        voice->released = 0;
        voice->level = instrument[0] * volume >> 6;
        /* Paula takes a new wave only when the old one comes round, but a new period at once: stopped first, or the old
           wave is heard at the new pitch */
        DMACON = 1 << channel;
        wait_lines(8);
        REG32(AUD(channel)) = (u32)instrument + 36 + offset[halving];
        REG16(AUD(channel) + 4) = 128 >> halving;
        REG16(AUD(channel) + 6) = period;
        REG16(AUD(channel) + 8) = voice->level;
        DMACON = 0x8000 | 1 << channel;
    }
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
        int level;
        if (!voice->instrument)
            continue;
        voice->age++;
        if (voice->released) {
            level = voice->level - voice->instrument[32];
        } else {
            int at = voice->age >> 1;
            level = voice->instrument[at > 31 ? 31 : at] * voice->volume >> 6;
        }
        voice->level = level < 0 ? 0 : level;
        REG16(AUD(channel_of[v]) + 8) = voice->level;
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
