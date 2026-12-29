/* The machine: libraries, memory, files, the keyboard and the vertical blank. The system stays alive, so that floors
 * can be read through AmigaDOS from whatever disk there is; the program only takes the display, the blitter and the
 * sound. Only calls of Kickstart 1.2 are used. */
#include "game.h"

extern struct ExecBase *SysBase;
extern u8 *workbench;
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

/* A message port and an IOStdReq, made by hand: exec makes them itself only from version 36. */
static struct {
    void *succ, *pred;
    u8 type;
    s8 priority;
    const char *name;
    u8 flags, signal;
    void *task;
    void *head, *tail, *tail_pred;
    u8 list_type, pad;
} port;
static u32 request[12];
_Static_assert(sizeof port == 34, "a MsgPort");

typedef struct { u8 *at; u32 size; } Block;
static Block blocks[24];
static int block_count;
static int device_open, server_added, handler_added;
static s32 old_priority;

void *memset(void *to, int value, unsigned long n)
{
    u8 *p = to;
    if (!(((u32)p | n) & 3)) {
        u32 v = (u8)value * 0x01010101UL;
        for (n >>= 2; n--; p += 4)
            *(u32 *)p = v;
        return to;
    }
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

static s32 exec_d0(s32 value, int offset)
{
    register void *a6 __asm__("a6") = SysBase;
    register s32 d0 __asm__("d0") = value;
    register void *a0 __asm__("a0") = (u8 *)SysBase + offset;
    __asm__ volatile("jsr (%%a0)" : "+r"(d0), "+r"(a0) : "r"(a6) : "d1", "a1", "cc", "memory");
    return d0;
}

static s32 dos_d1(s32 value, int offset)
{
    register void *a6 __asm__("a6") = DOSBase;
    register s32 d1 __asm__("d1") = value;
    register void *a0 __asm__("a0") = (u8 *)DOSBase + offset;
    register s32 d0 __asm__("d0");
    __asm__ volatile("jsr (%%a0)" : "=r"(d0), "+r"(d1), "+r"(a0) : "r"(a6) : "a1", "cc", "memory");
    return d0;
}

u32 memory_free(u32 flags)
{
    register void *a6 __asm__("a6") = SysBase;
    register u32 d1 __asm__("d1") = flags;
    register u32 d0 __asm__("d0");
    __asm__ volatile("jsr -216(%%a6)" : "=r"(d0), "+r"(d1) : "r"(a6) : "a0", "a1", "cc", "memory");
    return d0;
}

static void send(u16 command, void *data)
{
    u8 *r = (u8 *)request;
    *(u16 *)(r + 28) = command;
    *(void **)(r + 40) = data;
    DoIO(request);
}

int system_open(void)
{
    u8 *task;
    s32 signal;
    DOSBase = OpenLibrary("dos.library", 0);
    GfxBase = OpenLibrary("graphics.library", 0);
    if (!DOSBase || !GfxBase)
        return 0;
    task = (u8 *)FindTask(0);
    old_priority = SetTaskPri(task, 4);
    *(s32 *)(task + 184) = -1;          /* pr_WindowPtr: a missing disk is an error, not a window nobody sees */
    if (workbench && be32(workbench + 28))      /* started from an icon: into its drawer */
        dos_d1(be32((u8 *)be32(workbench + 36)), -126);         /* CurrentDir(sm_ArgList->wa_Lock) */
    signal = exec_d0(-1, -330);         /* AllocSignal */
    if (signal < 0)
        return 0;
    port.type = 4;
    port.signal = signal;
    port.task = task;
    port.head = &port.tail;
    port.tail = 0;
    port.tail_pred = &port.head;
    ((u8 *)request)[8] = 5;             /* a message */
    *(void **)((u8 *)request + 14) = &port;
    *(u16 *)((u8 *)request + 18) = sizeof request;
    if (OpenDevice("input.device", 0, request, 0))
        return 0;
    device_open = 1;
    send(9, &reader);                   /* IND_ADDHANDLER */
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
    if (GfxBase)
        video_close();
    if (handler_added)
        send(10, &reader);              /* IND_REMHANDLER */
    if (device_open) {
        CloseDevice(request);
        exec_d0(port.signal, -336);     /* FreeSignal */
    }
    handler_added = device_open = 0;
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

void *memory_if(u32 size, u32 flags)
{
    void *at = block_count == 24 ? 0 : AllocMem(size, flags | MEMF_CLEAR);
    if (!at)
        return 0;
    blocks[block_count].at = at;
    blocks[block_count].size = size;
    block_count++;
    return at;
}

void *memory(u32 size, u32 flags)
{
    void *at = memory_if(size, flags);
    if (!at)
        fail(flags & MEMF_CHIP ? "not enough chip memory" : "not enough memory");
    return at;
}

/* The data lies beside the program: in the drawer one is in, or (from version 36) in the program's own. */
static s32 open_data(const char *name)
{
    static const char *const places[2] = { "data/", "PROGDIR:data/" };
    int place;
    for (place = 0; place < 2; place++) {
        char path[64];
        const char *p = places[place], *n = name;
        int i = 0;
        s32 file;
        while (*p)
            path[i++] = *p++;
        while (*n && i < 62)
            path[i++] = *n++;
        path[i] = 0;
        file = Open(path, 1005);
        if (file)
            return file;
    }
    return 0;
}

void load_part(const char *name, u32 offset, void *to, u32 length)
{
    s32 file = open_data(name), got;
    if (!file)
        fail(name);
    if (offset)
        Seek(file, offset, -1);
    got = Read(file, to, length);
    Close(file);
    if (got != length)
        fail(name);
}

u32 load_all(const char *name, void *to, u32 room)
{
    s32 file = open_data(name), got;
    if (!file)
        fail(name);
    got = Read(file, to, room);
    Close(file);
    if (got <= 0)
        fail(name);
    return got;
}

void *load_file(const char *name, u32 flags)
{
    s32 file = open_data(name), length;
    void *at;
    if (!file)
        fail(name);
    Seek(file, 0, 1);
    length = Seek(file, 0, -1);
    at = memory_if(length, flags);
    if (!at || Read(file, at, length) != length) {
        Close(file);
        fail(name);
    }
    Close(file);
    return at;
}

void save_text(const char *name, const char *text, u32 length)
{
    s32 file = Open(name, 1006);
    if (file) {
        Write(file, text, length);
        Close(file);
    }
}

void wait_lines(int lines)
{
    while (lines--) {
        u8 line = VPOSR32 >> 8;
        while ((u8)(VPOSR32 >> 8) == line)
            ;
    }
}

void wait_frame(void)
{
    u32 now = frames;
    while (frames == now)
        ;
}

/* Says why, in the shell and in a file beside the program, gives the machine back and leaves. */
void fail(const char *what)
{
    static const char why[] = "BevyWolf stopped: ";
    int n = 0;
    char text[96];
    const char *p;
    s32 shell = workbench ? 0 : dos_d1(0, -60);         /* Output */
    for (p = why; *p; p++)
        text[n++] = *p;
    for (p = what; *p && n < 94; p++)
        text[n++] = *p;
    text[n++] = '\n';
    save_text("bevywolf-error.txt", text, n);
    if (shell)
        Write(shell, text, n);
    system_close();
    leave(20);
}
