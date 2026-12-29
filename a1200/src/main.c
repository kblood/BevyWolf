/* BevyWolf on an Amiga 1200: the whole game in 256 colours, on the machine as it came (68020, 2 MB chip memory).
 *
 * The view is cast in 160 columns and 80 rows into a buffer of one byte a dot, converted to 8 bitplanes and shown
 * with every dot two wide and two high above the game's status bar. The data is converted from the user's own game
 * files (a500/convert, --a1200) and read floor by floor through AmigaDOS.
 *
 * Arguments: `bench` measures 256 pictures on floor 1 (or `floor N`) and leaves, writing bench.txt. */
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
    loading_screen();
    menu_data();
    sound_open();
    if (word(args, length, "log"))
        game_log();

    if (bench) {
        new_game(2, first);
        if (load_floor(first)) {
            start_floor();
            game_entered();
            bench_start_run();
            while (!bench_done && game_frame() == RESULT_NONE)
                ;
            bench_report();
        }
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
            chosen_floor = first;
        skip = 0;
        if (!choice)
            break;
        if (choice == 2) {
            loading_screen();
            new_game(chosen_skill, chosen_floor);
            if (!load_floor(chosen_floor))
                continue;
            start_floor();
            playing = 1;
        }
        game_entered();
        for (;;) {
            int result = game_frame(), next;
            if (result == RESULT_NONE)
                continue;
            if (result == RESULT_MENU) {
                show_full();
                break;
            }
            if (result == RESULT_DEAD) {
                game_over();
                playing = 0;
                break;
            }
            floor_done(result);
            next = floor_after(result);
            if (next != 255) {
                loading_screen();
                if (load_floor(next)) {
                    start_floor();
                    game_entered();
                    continue;
                }
            }
            episode_done();
            playing = 0;
            break;
        }
    }
    system_close();
    return 0;
}
