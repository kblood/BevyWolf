/* The machine: libraries, memory, files, the keyboard and the vertical blank. The system stays alive, so that floors
 * can be read through AmigaDOS; the program only takes the display and the sound. */
#include "game.h"

extern struct ExecBase *SysBase;
void *DOSBase, *GfxBase;

volatile u32 frames;
volatile u8 keys[128], pressed[128];

void leave(int code) __attribute__((noreturn));
void vblank_server(void);
void input_handler(void);

/* An exec node and an Interrupt. */
typedef struct {
    void *succ, *pred;
    u8 type;
    s8 priority;
    const char *name;
    void *data;
    void (*code)(void);
} Interrupt;

static Interrupt blank = { 0, 0, 2, -60, "BevyWolf blank", 0, vblank_server };
static Interrupt reader = { 0, 0, 2, 60, "BevyWolf keys", 0, input_handler };

typedef struct { u8 *at; u32 size; } Block;
static Block blocks[24];
static int block_count;
static void *port, *request;
static int device_open, server_added, handler_added;
static s32 old_priority;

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
    if (!(((u32)p | (u32)q | n) & 3)) {
        for (n >>= 2; n--; p += 4, q += 4)
            *(u32 *)p = *(const u32 *)q;
        return to;
    }
    while (n--)
        *p++ = *q++;
    return to;
}

void on_vblank(void)
{
    frames++;
    video_vblank();
    sound_vblank();
}

static void send(u16 command, void *data)
{
    u8 *r = request;
    *(u16 *)(r + 28) = command;
    *(void **)(r + 40) = data;
    DoIO(request);
}

int system_open(void)
{
    DOSBase = OpenLibrary("dos.library", 37);
    GfxBase = OpenLibrary("graphics.library", 39);
    if (!DOSBase || !GfxBase)
        return 0;
    old_priority = SetTaskPri((void *)FindTask(0), 4);
    port = CreateMsgPort();
    if (!port)
        return 0;
    request = CreateIORequest(port, 48);
    if (!request || OpenDevice("input.device", 0, request, 0))
        return 0;
    device_open = 1;
    send(9, &reader);           /* IND_ADDHANDLER */
    handler_added = 1;
    return 1;
}

/* Called once the display and the sound are ready to be driven. */
void start_interrupts(void)
{
    AddIntServer(5, &blank);
    server_added = 1;
}

void system_close(void)
{
    if (server_added)
        RemIntServer(5, &blank);
    server_added = 0;
    sound_close();
    video_close();
    if (handler_added)
        send(10, &reader);      /* IND_REMHANDLER */
    if (device_open)
        CloseDevice(request);
    if (request)
        DeleteIORequest(request);
    if (port)
        DeleteMsgPort(port);
    handler_added = device_open = 0;
    request = port = 0;
    while (block_count) {
        block_count--;
        FreeMem(blocks[block_count].at, blocks[block_count].size);
    }
    SetTaskPri((void *)FindTask(0), old_priority);
    if (GfxBase)
        CloseLibrary(GfxBase);
    if (DOSBase)
        CloseLibrary(DOSBase);
}

void *memory(u32 size, u32 flags)
{
    void *at = AllocMem(size, flags | MEMF_CLEAR);
    if (!at || block_count == 24)
        fail("not enough memory");
    blocks[block_count].at = at;
    blocks[block_count].size = size;
    block_count++;
    return at;
}

void release(void *at)
{
    int i;
    for (i = 0; i < block_count; i++)
        if (blocks[i].at == at) {
            FreeMem(blocks[i].at, blocks[i].size);
            blocks[i] = blocks[--block_count];
            return;
        }
}

static s32 open_data(const char *name)
{
    char path[64] = "PROGDIR:data/";
    int i = 13;
    while (*name && i < 62)
        path[i++] = *name++;
    path[i] = 0;
    return Open(path, 1005);
}

u32 load_part(const char *name, u32 offset, void *to, u32 length)
{
    s32 file = open_data(name), got;
    if (!file)
        fail(name);
    if (offset)
        Seek(file, offset, -1);
    got = Read(file, to, length);
    Close(file);
    if (got < 0)
        fail(name);
    return got;
}

void *load_file(const char *name, u32 flags, u32 *size)
{
    s32 file = open_data(name), length;
    void *at;
    if (!file)
        fail(name);
    Seek(file, 0, 1);
    length = Seek(file, 0, -1);
    at = memory(length, flags);
    if (Read(file, at, length) != length) {
        Close(file);
        fail(name);
    }
    Close(file);
    if (size)
        *size = length;
    return at;
}

void save_text(const char *name, const char *text, u32 length)
{
    s32 file;
    char path[64] = "PROGDIR:";
    int i = 8;
    while (*name && i < 62)
        path[i++] = *name++;
    path[i] = 0;
    file = Open(path, 1006);
    if (file) {
        Write(file, text, length);
        Close(file);
    }
}

u32 clock_lines(void)
{
    u32 f, line;
    do {
        f = frames;
        line = (VPOSR32 >> 8) & 0x7ff;
    } while (f != frames);
    return f * 313 + line;
}

void wait_lines(int lines)
{
    while (lines--) {
        u8 line = VPOSR32 >> 8;
        while ((u8)(VPOSR32 >> 8) == line)
            ;
    }
}

/* Says why in a file beside the program, gives the machine back and leaves. */
void fail(const char *what)
{
    static const char why[] = "BevyWolf could not start: ";
    int n = 0;
    char text[96];
    const char *p;
    for (p = why; *p; p++)
        text[n++] = *p;
    for (p = what; *p && n < 94; p++)
        text[n++] = *p;
    text[n++] = '\n';
    save_text("bevywolf-error.txt", text, n);
    system_close();
    leave(20);
}
