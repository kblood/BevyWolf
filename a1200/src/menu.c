/* The title, the menu, and the screens between floors. */
#include "game.h"

u8 chosen_skill = 2, chosen_floor;
static const u8 *pics;

#define EPISODES (FLOOR_COUNT / 10 ? FLOOR_COUNT / 10 : 1)

/* colour numbers of the game's palette */
#define BACK 0x29
#define PLAIN 0x17
#define CHOSEN 0x0e
#define TITLE_COLOUR 0x0f

enum { UP = 1, DOWN = 2, SELECT = 4, BACKWARDS = 8 };

void menu_data(void)
{
    pics = load_file("pics.dat", MEMF_ANY, 0);
}

static const u8 *picture(int n) { return pics + be32(pics + 4 * n); }

static int held(void)
{
    u16 stick = JOY1DAT;
    int h = 0;
    if (keys[0x4c] || ((stick >> 8 ^ stick >> 9) & 1))
        h |= UP;
    if (keys[0x4d] || ((stick ^ stick >> 1) & 1))
        h |= DOWN;
    if (keys[0x44] || keys[0x40] || keys[0x63] || !(CIAA_PRA & 0x80) || !(CIAA_PRA & 0x40))
        h |= SELECT;
    if (keys[0x45] || !(POTGOR & 0x0400))
        h |= BACKWARDS;
    return h;
}

/* What has just been pressed: what is down now and was not. */
static int ask(void)
{
    static int before;
    int now, fresh;
    WaitTOF();
    now = held();
    fresh = now & ~before;
    before = now;
    /* a key pressed and let go between two looks */
    if (pressed[0x44] || pressed[0x40])
        fresh |= SELECT;
    if (pressed[0x45])
        fresh |= BACKWARDS;
    if (pressed[0x4c])
        fresh |= UP;
    if (pressed[0x4d])
        fresh |= DOWN;
    memset((void *)pressed, 0, sizeof pressed);
    return fresh;
}

static void settle(void)
{
    ask();
    ask();
}

static void centred(int y, const char *text, u8 colour)
{
    full_text((320 - text_width(text)) / 2, y, text, colour);
}

static void any_key(void)
{
    settle();
    while (!(ask() & (SELECT | BACKWARDS)))
        ;
}

void loading_screen(void)
{
    stop_song();
    full_clear(BACK);
    centred(90, "Get Psyched!", TITLE_COLOUR);
    show_full();
}

int title_screen(void)
{
    full_picture(picture(P_TITLE), 0, 0, 320, 200);
    show_full();
    start_song(SONG_TITLE, 4);
    any_key();
    return 1;
}

/* A column of choices; -1: backed out. `faces` are pictures shown beside, one per choice. */
static int choose(const char *title, const char *const *items, int count, int at, const u8 *art, int art_width, int art_height)
{
    int redraw = 1, top = 110 - count * 8;
    if (top < 44)
        top = 44;
    full_clear(BACK);
    centred(16, title, TITLE_COLOUR);
    show_full();
    settle();
    for (;;) {
        int got, i;
        if (redraw) {
            for (i = 0; i < count; i++) {
                full_rect(40, top + i * 18, 224, FONT_HEIGHT, BACK);
                full_text(48, top + i * 18, items[i], i == at ? CHOSEN : PLAIN);
            }
            full_rect(24, top, 16, count * 18, BACK);
            full_text(28, top + at * 18, ">", CHOSEN);
            if (art)
                full_picture(art + at * art_width * art_height, 264, 90, art_width, art_height);
            redraw = 0;
        }
        got = ask();
        if (got & UP)
            at = at ? at - 1 : count - 1, redraw = 1;
        if (got & DOWN)
            at = at + 1 == count ? 0 : at + 1, redraw = 1;
        if (got & SELECT)
            return at;
        if (got & BACKWARDS)
            return -1;
    }
}

int main_menu(int playing)
{
    static const char *const episodes[6] = { "Escape from Wolfenstein", "Operation: Eisenfaust", "Die, Fuhrer, Die!", "A Dark Secret",
                                             "Trail of the Madman", "Confrontation" };
    static const char *const skills[4] = { "Can I play, Daddy?", "Don't hurt me.", "Bring 'em on!", "I am Death incarnate!" };
    int at = 0;
    start_song(SONG_MENU, 4);
    for (;;) {
        const char *items[5];
        int what[5], n = 0, got;
        if (playing)
            what[n] = 1, items[n++] = "Back to game";
        what[n] = 2, items[n++] = "New game";
        what[n] = 3, items[n++] = sound_on ? "Sound: on" : "Sound: off";
        what[n] = 4, items[n++] = music_on ? "Music: on" : "Music: off";
        what[n] = 0, items[n++] = "Quit";
        if (at >= n)
            at = 0;
        got = choose("BevyWolf", items, n, at, 0, 0, 0);
        if (got < 0) {
            if (playing)
                return 1;
            continue;
        }
        at = got;
        switch (what[got]) {
        case 0: return 0;
        case 1: return 1;
        case 3: sound_on = !sound_on; break;
        case 4:
            music_on = !music_on;
            if (music_on)
                start_song(SONG_MENU, 4);
            else
                stop_song();
            break;
        case 2: {
            int episode = 0, skill;
            for (;;) {
                if (EPISODES > 1) {
                    episode = choose("Which episode?", episodes, EPISODES > 6 ? 6 : EPISODES, episode, picture(P_EPISODES), 48, 24);
                    if (episode < 0)
                        break;
                }
                skill = choose("How tough are you?", skills, 4, chosen_skill, picture(P_SKILLS), 24, 32);
                if (skill >= 0) {
                    chosen_skill = skill;
                    chosen_floor = episode * 10;
                    return 2;
                }
                if (EPISODES <= 1)
                    break;
            }
            break;
        }
        }
    }
}

static void line(int y, const char *name, u32 value, const char *after)
{
    char text[12];
    int n = 0, x;
    char reversed[10];
    int m = 0;
    do {
        reversed[m++] = '0' + value % 10;
        value /= 10;
    } while (value);
    while (m)
        text[n++] = reversed[--m];
    text[n] = 0;
    full_text(72, y, name, PLAIN);
    x = full_text(208, y, text, TITLE_COLOUR);
    full_text(x, y, after, TITLE_COLOUR);
}

static u32 percent(u32 part, u32 all) { return all ? part * 100 / all : 100; }

void floor_done(int result)
{
    u32 seconds = stats.time / 50;
    start_song(SONG_ENDLEVEL, 4);
    full_clear(BACK);
    centred(24, result == RESULT_SECRET ? "Secret elevator!" : "Floor completed", TITLE_COLOUR);
    line(60, "Floor", me.floor % 10 + 1, "");
    line(78, "Seconds", seconds, "");
    line(96, "Kills", percent(stats.kills, stats.enemies), "%");
    line(114, "Secrets", percent(stats.secrets, stats.secrets_all), "%");
    line(132, "Treasure", percent(stats.treasure, stats.treasure_all), "%");
    line(150, "Score", me.score, "");
    show_full();
    any_key();
}

void episode_done(void)
{
    start_song(SONG_ENDGAME, 4);
    full_clear(BACK);
    centred(60, "You have escaped!", TITLE_COLOUR);
    centred(84, "The episode is won.", PLAIN);
    line(120, "Score", me.score, "");
    show_full();
    any_key();
}

void game_over(void)
{
    full_clear(0);
    centred(80, "Game over", 0x04);
    line(120, "Score", me.score, "");
    show_full();
    any_key();
}
