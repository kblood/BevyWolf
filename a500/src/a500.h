/* The hardware, the layout of chip memory and what the parts of the program share. */
#ifndef A500_H
#define A500_H

#include <stdint.h>
#include "data.h"

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef int8_t s8;
typedef int16_t s16;
typedef int32_t s32;

#define REG16(a) (*(volatile u16 *)(a))
#define REG32(a) (*(volatile u32 *)(a))
#define CUSTOM 0xdff000
#define DMACONR REG16(CUSTOM + 0x002)
#define VPOSR REG32(CUSTOM + 0x004)
#define JOY0DAT REG16(CUSTOM + 0x00a)
#define JOY1DAT REG16(CUSTOM + 0x00c)
#define POTGOR REG16(CUSTOM + 0x016)
#define INTREQR REG16(CUSTOM + 0x01e)
#define BLTCON0 REG16(CUSTOM + 0x040)
#define BLTCON1 REG16(CUSTOM + 0x042)
#define BLTDPT REG32(CUSTOM + 0x054)
#define BLTSIZE REG16(CUSTOM + 0x058)
#define BLTDMOD REG16(CUSTOM + 0x066)
#define COP1LC REG32(CUSTOM + 0x080)
#define COPJMP1 REG16(CUSTOM + 0x088)
#define DMACON REG16(CUSTOM + 0x096)
#define INTENA REG16(CUSTOM + 0x09a)
#define INTREQ REG16(CUSTOM + 0x09c)
#define ADKCON REG16(CUSTOM + 0x09e)
#define AUD(n) (CUSTOM + 0x0a0 + 16 * (n))
#define POTGO REG16(CUSTOM + 0x034)
#define COLOR(n) REG16(CUSTOM + 0x180 + 2 * (n))

#define CIAA_PRA (*(volatile u8 *)0xbfe001)
#define CIAA_DDRA (*(volatile u8 *)0xbfe201)
#define CIAA_SDR (*(volatile u8 *)0xbfec01)
#define CIAA_ICR (*(volatile u8 *)0xbfed01)
#define CIAA_CRA (*(volatile u8 *)0xbfee01)
#define CIAB_ICR (*(volatile u8 *)0xbfdd00)

/* Chip memory, fixed: nothing else runs. */
#define COPPER_AT 0x01000
#define NOSPRITE_AT 0x02800
#define SILENCE_AT 0x02900
#define BAR_AT 0x03000          /* 40 lines of 4 planes: 6400 bytes */
#define VIEW_AT 0x05000         /* three pictures of the view, 11520 bytes each */
#define VIEW_BYTES 11520
#define SCALERS_AT 0x0e000
#define CHIPDATA_AT 0x50000     /* boot.S depacks the chip block here */
#define CHIP_TOP 0x80000

#define ROW_BYTES 160           /* a row of the view: 4 planes of 40 bytes */

#endif
