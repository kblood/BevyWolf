/* The hardware and the little of AmigaOS this program uses, without the NDK's headers. */
#ifndef AMIGA_H
#define AMIGA_H

typedef unsigned char u8;
typedef signed char s8;
typedef unsigned short u16;
typedef signed short s16;
typedef unsigned long u32;
typedef signed long s32;

#define REG8(a) (*(volatile u8 *)(a))
#define REG16(a) (*(volatile u16 *)(a))
#define REG32(a) (*(volatile u32 *)(a))
#define CUSTOM(n) REG16(0xdff000 + (n))

#define DMACON CUSTOM(0x096)
#define VPOSR32 REG32(0xdff004)
#define JOY0DAT CUSTOM(0x00a)
#define JOY1DAT CUSTOM(0x00c)
#define POTGOR CUSTOM(0x016)
#define POTGO CUSTOM(0x034)
#define COP1LC REG32(0xdff080)
#define COPJMP1 CUSTOM(0x088)
#define FMODE CUSTOM(0x1fc)
#define AUD(c) (0xdff0a0 + 16 * (c))
#define CIAA_PRA REG8(0xbfe001)

#define MEMF_ANY 0
#define MEMF_CHIP 2
#define MEMF_CLEAR 0x10000

extern struct ExecBase *SysBase;
extern void *DOSBase, *GfxBase;

/* A library call: the base in a6, arguments in the registers the library names. */
#define LIB0(type, base, offset) ({ register void *_a6 __asm__("a6") = (base); register type _d0 __asm__("d0"); \
    __asm__ volatile("jsr %c2(%%a6)" : "=r"(_d0) : "r"(_a6), "i"(offset) : "d1", "a0", "a1", "cc", "memory"); _d0; })

static inline void *AllocMem(u32 size, u32 flags)
{
    register void *a6 __asm__("a6") = SysBase;
    register u32 d0 __asm__("d0") = size;
    register u32 d1 __asm__("d1") = flags;
    __asm__ volatile("jsr -198(%%a6)" : "+r"(d0), "+r"(d1) : "r"(a6) : "a0", "a1", "cc", "memory");
    return (void *)d0;
}

static inline void FreeMem(void *at, u32 size)
{
    register void *a6 __asm__("a6") = SysBase;
    register void *a1 __asm__("a1") = at;
    register u32 d0 __asm__("d0") = size;
    __asm__ volatile("jsr -210(%%a6)" : "+r"(a1), "+r"(d0) : "r"(a6) : "d1", "a0", "cc", "memory");
}

static inline void *OpenLibrary(const char *name, u32 version)
{
    register void *a6 __asm__("a6") = SysBase;
    register const char *a1 __asm__("a1") = name;
    register u32 d0 __asm__("d0") = version;
    __asm__ volatile("jsr -552(%%a6)" : "+r"(a1), "+r"(d0) : "r"(a6) : "d1", "a0", "cc", "memory");
    return (void *)d0;
}

static inline void CloseLibrary(void *library)
{
    register void *a6 __asm__("a6") = SysBase;
    register void *a1 __asm__("a1") = library;
    __asm__ volatile("jsr -414(%%a6)" : "+r"(a1) : "r"(a6) : "d0", "d1", "a0", "cc", "memory");
}

/* exec calls that take one pointer in a1 (or a0) and answer in d0 */
#define EXEC_A1(name, offset) static inline u32 name(void *x) { register void *a6 __asm__("a6") = SysBase; \
    register void *a1 __asm__("a1") = x; register u32 d0 __asm__("d0"); \
    __asm__ volatile("jsr " #offset "(%%a6)" : "=r"(d0), "+r"(a1) : "r"(a6) : "d1", "a0", "cc", "memory"); return d0; }
#define EXEC_A0(name, offset) static inline u32 name(void *x) { register void *a6 __asm__("a6") = SysBase; \
    register void *a0 __asm__("a0") = x; register u32 d0 __asm__("d0"); \
    __asm__ volatile("jsr " #offset "(%%a6)" : "=r"(d0), "+r"(a0) : "r"(a6) : "d1", "a1", "cc", "memory"); return d0; }

EXEC_A1(FindTask, -294)
EXEC_A1(CloseDevice, -450)
EXEC_A1(DoIO, -456)
EXEC_A1(ReplyMsg, -378)
EXEC_A0(WaitPort, -384)
EXEC_A0(GetMsg, -372)
EXEC_A0(DeleteMsgPort, -672)
EXEC_A0(DeleteIORequest, -660)

static inline void *CreateMsgPort(void)
{
    register void *a6 __asm__("a6") = SysBase;
    register void *d0 __asm__("d0");
    __asm__ volatile("jsr -666(%%a6)" : "=r"(d0) : "r"(a6) : "d1", "a0", "a1", "cc", "memory");
    return d0;
}

static inline void *CreateIORequest(void *port, u32 size)
{
    register void *a6 __asm__("a6") = SysBase;
    register void *a0 __asm__("a0") = port;
    register u32 d0 __asm__("d0") = size;
    __asm__ volatile("jsr -654(%%a6)" : "+r"(a0), "+r"(d0) : "r"(a6) : "d1", "a1", "cc", "memory");
    return (void *)d0;
}

static inline s32 OpenDevice(const char *name, u32 unit, void *request, u32 flags)
{
    register void *a6 __asm__("a6") = SysBase;
    register const char *a0 __asm__("a0") = name;
    register void *a1 __asm__("a1") = request;
    register u32 d0 __asm__("d0") = unit;
    register u32 d1 __asm__("d1") = flags;
    __asm__ volatile("jsr -444(%%a6)" : "+r"(a0), "+r"(a1), "+r"(d0), "+r"(d1) : "r"(a6) : "cc", "memory");
    return (s8)d0;
}

static inline void AddIntServer(u32 number, void *interrupt)
{
    register void *a6 __asm__("a6") = SysBase;
    register u32 d0 __asm__("d0") = number;
    register void *a1 __asm__("a1") = interrupt;
    __asm__ volatile("jsr -168(%%a6)" : "+r"(d0), "+r"(a1) : "r"(a6) : "d1", "a0", "cc", "memory");
}

static inline void RemIntServer(u32 number, void *interrupt)
{
    register void *a6 __asm__("a6") = SysBase;
    register u32 d0 __asm__("d0") = number;
    register void *a1 __asm__("a1") = interrupt;
    __asm__ volatile("jsr -174(%%a6)" : "+r"(d0), "+r"(a1) : "r"(a6) : "d1", "a0", "cc", "memory");
}

static inline s32 SetTaskPri(void *task, s32 priority)
{
    register void *a6 __asm__("a6") = SysBase;
    register void *a1 __asm__("a1") = task;
    register u32 d0 __asm__("d0") = priority;
    __asm__ volatile("jsr -300(%%a6)" : "+r"(a1), "+r"(d0) : "r"(a6) : "d1", "a0", "cc", "memory");
    return d0;
}

static inline s32 Open(const char *name, s32 mode)
{
    register void *a6 __asm__("a6") = DOSBase;
    register u32 d1 __asm__("d1") = (u32)name;
    register u32 d2 __asm__("d2") = mode;
    register s32 d0 __asm__("d0");
    __asm__ volatile("jsr -30(%%a6)" : "=r"(d0), "+r"(d1), "+r"(d2) : "r"(a6) : "a0", "a1", "cc", "memory");
    return d0;
}

static inline s32 Close(s32 file)
{
    register void *a6 __asm__("a6") = DOSBase;
    register u32 d1 __asm__("d1") = file;
    register s32 d0 __asm__("d0");
    __asm__ volatile("jsr -36(%%a6)" : "=r"(d0), "+r"(d1) : "r"(a6) : "a0", "a1", "cc", "memory");
    return d0;
}

#define DOS3(name, offset) static inline s32 name(s32 file, const void *buffer, s32 length) { register void *a6 __asm__("a6") = DOSBase; \
    register u32 d1 __asm__("d1") = file; register u32 d2 __asm__("d2") = (u32)buffer; register u32 d3 __asm__("d3") = length; \
    register s32 d0 __asm__("d0"); \
    __asm__ volatile("jsr " #offset "(%%a6)" : "=r"(d0), "+r"(d1), "+r"(d2), "+r"(d3) : "r"(a6) : "a0", "a1", "cc", "memory"); return d0; }
DOS3(Read, -42)
DOS3(Write, -48)

/* mode: -1 from the beginning, 0 from here, 1 from the end; answers where one was before */
static inline s32 Seek(s32 file, s32 offset, s32 mode)
{
    register void *a6 __asm__("a6") = DOSBase;
    register u32 d1 __asm__("d1") = file;
    register u32 d2 __asm__("d2") = offset;
    register u32 d3 __asm__("d3") = mode;
    register s32 d0 __asm__("d0");
    __asm__ volatile("jsr -66(%%a6)" : "=r"(d0), "+r"(d1), "+r"(d2), "+r"(d3) : "r"(a6) : "a0", "a1", "cc", "memory");
    return d0;
}

static inline void LoadView(void *view)
{
    register void *a6 __asm__("a6") = GfxBase;
    register void *a1 __asm__("a1") = view;
    __asm__ volatile("jsr -222(%%a6)" : "+r"(a1) : "r"(a6) : "d0", "d1", "a0", "cc", "memory");
}

static inline void WaitTOF(void)
{
    register void *a6 __asm__("a6") = GfxBase;
    __asm__ volatile("jsr -270(%%a6)" : : "r"(a6) : "d0", "d1", "a0", "a1", "cc", "memory");
}

#endif
