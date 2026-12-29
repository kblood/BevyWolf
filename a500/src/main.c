/* BevyWolf on an Amiga 500: the whole game with a small engine of its own, on a 68000 with 512 KB chip and 512 KB slow
 * memory. The data is converted from the user's own game files (a500/convert) and read floor by floor through AmigaDOS.
 *
 * Arguments: `floor N` begins there (0 to 59) without title and menu; `bench A B` measures the floors from A to B, 64
 * pictures each, `bench A` 256 pictures of one, and writes bench.txt; `nomusic` leaves the music off; `log` tells a test where things lie. */
#include "game.h"

static int word(const char *args, u32 length, const char *wanted)
{
    u32 i, j;
    for (i = 0; i < length; i++) {
        for (j = 0; wanted[j] && i + j < length && args[i + j] == wanted[j]; j++)
            ;
        if (!wanted[j])
            return i + j;
    }
    return 0;
}

static int value(const char *args, u32 length, int at)
{
    int v = 0;
    while (at < length && args[at] == ' ')
        at++;
    while (at < length && args[at] >= '0' && args[at] <= '9')
        v = v * 10 + args[at++] - '0';
    return v;
}

int main(const char *args, u32 length)
{
    int bench = word(args, length, "bench"), at = word(args, length, "floor");
    int first = at ? value(args, length, at) : 0;
    int playing = 0, skip = at;

    if (!system_open()) {
        system_close();
        return 20;
    }
    game_data();
    game_memory();
    if (word(args, length, "nomusic"))
        music_on = 0;
    if (word(args, length, "log"))
        game_log();
    if (bench) {
        int last;
        first = value(args, length, bench);
        while (bench < length && args[bench] == ' ')
            bench++;
        while (bench < length && args[bench] >= '0' && args[bench] <= '9')
            bench++;
        last = value(args, length, bench);
        new_game(2, first);
        bench_run(first, last > first ? last : first, last > first ? 64 : 256);
        system_close();
        return 0;
    }
    if (!skip)
        title_screen();
    for (;;) {
        int choice = 2;
        if (!skip)
            choice = main_menu(playing);
        else
            chosen_floor = first < FLOOR_COUNT ? first : 0;
        skip = 0;
        if (!choice)
            break;
        if (choice == 2) {
            loading_screen(chosen_floor);
            new_game(chosen_skill, chosen_floor);
            load_floor(chosen_floor);
            start_floor();
            playing = 1;
        }
        game_entered();
        for (;;) {
            int result = game_frame(), next;
            if (result == RESULT_NONE)
                continue;
            game_left();
            if (result == RESULT_MENU)
                break;
            if (result == RESULT_DEAD) {
                game_over();
                playing = 0;
                break;
            }
            floor_done(result);
            next = floor_after(result);
            if (next == 255) {
                episode_done();
                playing = 0;
                break;
            }
            loading_screen(next);
            load_floor(next);
            start_floor();
            game_entered();
        }
    }
    system_close();
    return 0;
}
