# OPL2 (YM3812) FM core and AdLib/IMF playback: behavioural specification

Stage 1 of the clean-room process. Written only from the public sources in section 1.
No code from any source is reproduced. Bit layouts and formulas are restated in our own words.
Items the sources do not define are marked **UNSPECIFIED** (section 12).

---

## 1. Sources

| # | URL | Used for | Status |
|---|-----|----------|--------|
| S1 | https://moddingwiki.shikadi.net/wiki/OPL_chip | Register groups, operator and channel bit fields, BD register, waveform-select enable, frequency formula, clock chain (14.31818 MHz / 4 / 72 = 49716 Hz), connection and feedback modes, timers. | Read (summary via fetch). |
| S2 | https://saxxonpike.github.io/TechDocs/oplref.html | Operator register tables (0x20, 0x40, 0x60, 0x80, 0xE0), channel tables (0xA0, 0xB0, 0xC0), BD bits, channel-0 operator offsets (modulator 0x00, carrier 0x03), KSL values, MULTI meaning for index 0, TL step size. | Read (summary via fetch). Contains one typo in the frequency direction (see section 3). |
| S3 | https://moddingwiki.shikadi.net/wiki/IMF | IMF packet layout, 16-bit little-endian delay, 700 Hz rate for Wolfenstein 3-D, Type-0 / Type-1 files, end of file. | Read (summary via fetch). |
| S4 | https://moddingwiki.shikadi.net/wiki/SBI_Format | 16-byte operator/channel instrument block: byte order and target register of each byte, feedback/connection byte at block offset 10, padding at 11–15. | Read (summary via fetch). Offsets were inferred from field order, not stated. |
| S5 | https://moddingwiki.shikadi.net/wiki/AdLib_Instrument_Format | Cross-check only: confirms modulator block precedes carrier block and which register each field comes from. Its own layout is a different (54/80-byte, 16-bit-field) format and is **not** the 16-byte layout. | Read (summary via fetch). Several entries are self-marked "[verify this]". |
| S6 | https://moddingwiki.shikadi.net/wiki/Adlib_sound_effect | AdLib sound-effect playback: constant 140 Hz tick, note byte 0 = key-off (clears key-on bit, keeps block). | Read (summary via fetch). Non-zero note semantics are not defined there. |

Consulted but **not** used (not read, so nothing is taken from them):

- https://archive.gamedev.net/archive/reference/articles/article446.html (Jeffrey S. Lee, "Programming the AdLib/Sound Blaster FM chips"). Fetch returned HTTP 403. Lee's document is therefore **not** a source for this spec. Its envelope-rate tables and LFO rates are missing as a result (section 12).
- https://www.fit.vutbr.cz/~arnost/opl/opl3.html and https://www.fit.vut.cz/~arnost/opl/opl3.html (Arnošt Ondrej's OPL3 notes). Redirect followed; the target returned HTTP 404. Not used.
- https://www.shot.org/mirrors/misc/mindcandydvd.com/pub/drivers/Yamaha/yamaha_ym3812.pdf (Yamaha datasheet, Japanese). Listed in search results, not fetched. Not used.
- Emulator source trees appeared in search results. Deliberately not opened.

---

## 2. Register map, channel 0

The chip is addressed through an index register and a data register. Registers are write-only. Only the first register set is needed for OPL2.

### 2.1 Operator registers (channel 0)

The modulator is operator 0 and the carrier is operator 1 of the channel. Channel-0 operator offsets:

| Role | Slot | Offset |
|------|------|--------|
| Modulator | 0 | +0x00 |
| Carrier   | 1 | +0x03 |

Per-operator register addresses for channel 0 are therefore:

| Register base | Modulator address | Carrier address | Meaning |
|---|---|---|---|
| 0x20 | 0x20 | 0x23 | AM, VIB, EGT, KSR, MULT |
| 0x40 | 0x40 | 0x43 | KSL, TL |
| 0x60 | 0x60 | 0x63 | AR, DR |
| 0x80 | 0x80 | 0x83 | SL, RR |
| 0xE0 | 0xE0 | 0xE3 | WS |

Bit fields (bit 7 is the most significant bit):

**0x20 + offset**

| Bit | Name | Meaning |
|---|---|---|
| 7 | AM | Tremolo (amplitude LFO) enabled for this operator. |
| 6 | VIB | Vibrato (frequency LFO) enabled for this operator. |
| 5 | EGT | Sustain type. Set: the envelope holds at the sustain level until key-off. Clear: the envelope continues into release after decay (see section 4). |
| 4 | KSR | Key scale rate. Set: envelope rates depend more strongly on pitch. |
| 3–0 | MULT | Frequency multiplier index (table in section 4.3). |

**0x40 + offset**

| Bit | Name | Meaning |
|---|---|---|
| 7–6 | KSL | Key scale level: how much the output level falls as pitch rises. |
| 5–0 | TL | Total level. 0 = loudest, 63 = quietest. |

**0x60 + offset**

| Bit | Name | Meaning |
|---|---|---|
| 7–4 | AR | Attack rate. 0 = never reaches full level; 15 = immediate. |
| 3–0 | DR | Decay rate. 0 = no decay (stays at peak). |

**0x80 + offset**

| Bit | Name | Meaning |
|---|---|---|
| 7–4 | SL | Sustain level. 0 = loudest sustain, 15 = quietest. |
| 3–0 | RR | Release rate. 0 = never releases. |

**0xE0 + offset**

| Bit | Name | Meaning |
|---|---|---|
| 1–0 | WS | Waveform select (section 4.5). Takes effect only when test-register bit 5 is set (see 2.4). |

### 2.2 Channel registers (channel 0)

**0xA0** — low 8 bits of the 10-bit F-number (FNUM).

**0xB0**

| Bit | Name | Meaning |
|---|---|---|
| 5 | KON | Key on. Setting it starts the note. Setting it again while a note is sounding does not retrigger. Clearing it sends the note to release. |
| 4–2 | BLOCK | Octave block, 0–7. |
| 1–0 | FNUM hi | Upper 2 bits of FNUM (FNUM bits 9–8). |

**0xC0**

| Bit | Name | Meaning |
|---|---|---|
| 3–1 | FB | Feedback amount on operator 0. 0 = none; larger values = more feedback. |
| 0 | CNT | Connection. 0 = FM (operator 0 modulates operator 1). 1 = additive (both outputs summed). |

Bits 7–4 of 0xC0 are stereo/output routing in OPL3 and are ignored in OPL2 mode according to S1.

### 2.3 Chip-wide 0xBD (rhythm / depth)

| Bit | Meaning |
|---|---|
| 7 | Tremolo depth (deep/shallow). |
| 6 | Vibrato depth (deep/shallow). |
| 5 | Rhythm (percussion) mode enable. |
| 4–0 | Key-on for bass drum, snare, tom, top cymbal, hi-hat. |

Only needed if rhythm mode is implemented. Not required for melodic AdLib playback. Sources state that percussion mode shares operators with channels 6–8.

### 2.4 Register 0x01

Bit 5 enables the waveform-select field. When it is clear, every operator plays a sine wave regardless of 0xE0–0xE5 contents (S1). Other bits of 0x01 (test bits) are not specified for playback.

### 2.5 Other registers

Timers (0x02–0x04) and the status register are not needed for playback. S1 notes the timer interrupts are not connected to an IRQ line on real hardware.

---

## 3. Frequency

### 3.1 Clock chain

- Oscillator 14.31818 MHz, divided by 4 → 3.579545 MHz (OPL2 clock).
- Divided internally by 72 → native sample rate ≈ **49716 Hz** (S1). The sources use 49716 as the constant in the frequency formula.

### 3.2 F-number and block to frequency

For a channel with F-number `fnum` (0–1023) and `block` (0–7), the channel frequency in Hz is

    f = fnum × 49716 × 2^(block − 20)

Equivalently `f = fnum × 2^(block−20) × (clock / 72)`. This is the inverse of the formula given in S1 (`fnum = f × 2^(20−block) / 49716`).

**Note on S2:** S2 writes the formula as `Hz = FNUM × 2^(20−BLOCK) / 49716`. This has the exponent sign reversed relative to S1 and to the test vectors below (block 0 must be the lowest octave). Use the S1 direction.

### 3.3 Operator frequency and phase increment

An operator plays at `f_op = f × MULT`, where MULT is the value from section 4.3. Half of the MULT index 0 is 0.5.

Phase advance per **native** chip sample (49716 Hz), measured in cycles of the waveform:

    cycles_per_native_sample = fnum × 2^(block − 20) × MULT

For an arbitrary output rate `R` (the caller's sample rate), the phase advance per **output** sample is

    cycles_per_output_sample = f_op / R = fnum × 49716 × 2^(block − 20) × MULT / R

This form is implementation-neutral. It does not require resampling the chip. The phase accumulator width is not defined by the sources (section 12).

---

## 4. Operator model

### 4.1 Phase generator

A phase accumulator per operator advances by the increment in section 3.3 each output sample. The phase indexes the waveform table for the selected waveform (4.5). Vibrato (VIB) modulates the increment with the vibrato LFO. Tremolo (AM) modulates the output amplitude with the tremolo LFO.

### 4.2 Envelope generator

Four stages: attack, decay, sustain, release. Per S1 and S2:

- **Attack** runs at the rate AR (0x60 high nibble). Higher AR is faster. AR = 15 means immediate full level. AR = 0 means it never reaches full level.
- **Decay** runs from peak toward the sustain level at rate DR (0x60 low nibble). DR = 0 means no decay.
- **Sustain** level is set by SL (0x80 high nibble). Attenuation is `SL × 3 dB` (SL = 0 is loudest, SL = 15 is quietest; the top value is a special, near-silent case, per S1). The sustain stage holds only when EGT (0x20 bit 5) is set; otherwise the note moves on to release.
- **Release** runs at rate RR (0x80 low nibble) after key-off. RR = 0 never releases.
- Key scale rate (KSR, 0x20 bit 4) makes rates depend on pitch: higher notes have a shorter envelope.
- Total level (TL, 0x40 bits 5–0) attenuates the output; each step is 0.75 dB (S2). 0 is loudest.
- Key-scale level (KSL, 0x40 bits 7–6) attenuates the output per octave above the pitch of the channel (section 4.4).

Exact per-rate times (the rate tables) are **UNSPECIFIED** in our sources (section 12).

### 4.3 Frequency multiplier (MULT, 0x20 bits 3–0)

| MULT index | Multiplier |
|---|---|
| 0 | 0.5 |
| 1 | 1 |
| 2 | 2 |
| 3 | 3 |
| 4 | 4 |
| 5 | 5 |
| 6 | 6 |
| 7 | 7 |
| 8 | 8 |
| 9 | 9 |
| 10 | 10 |
| 11 | 10 |
| 12 | 12 |
| 13 | 12 |
| 14 | 15 |
| 15 | 15 |

Source: S1 (index 0 = half, 11 = 10, 12 = 12, 13 = 12, 14 = 15, 15 = 15). S2 gives only the index 0 value and states "2–15 implied". The table above is the one S1 gives. Indices 11, 13 and 15 are the values as listed in S1 and are worth confirming against the datasheet.

### 4.4 Key-scale level (KSL, 0x40 bits 7–6)

| KSL | Attenuation per octave of pitch |
|---|---|
| 0 | none |
| 1 | 3 dB |
| 2 | 1.5 dB |
| 3 | 6 dB |

Both S1 and S2 agree on these values. The two sources are not independent of each other, so treat them as **to be checked against the datasheet**. (Section 12.)

### 4.5 Waveforms

- The default is sine.
- When register 0x01 bit 5 is set, the 0xE0-range WS field selects a waveform.
- For OPL2, the WS field is 2 bits (values 0–3). S1 lists four OPL2 waveforms: 0 sine, 1 half-sine, 2 absolute sine, 3 pulse-sine. The shapes are not described in the sources read. S2 gives the same 2-bit WS field.
- Values beyond 3 (even-period sine, square, derived square) are described by S1 as OPL3-only.
- S1 gives the waveform names only; their exact sample shapes are **UNSPECIFIED** here.

### 4.6 LFOs (AM and VIB)

- Tremolo depth (BD bit 7): 1 dB or 4.8 dB (S2).
- Vibrato depth (BD bit 6): 7% or 14% of base frequency (S2).
- LFO **rates** are not stated by S1 or S2 and are **UNSPECIFIED**.

---

## 5. Connection and feedback

- **FM (CNT = 0):** operator 0 (modulator) output is the phase input to operator 1 (carrier). Only operator 1 is heard.
- **Additive (CNT = 1):** both operators are heard; outputs are summed.
- **Feedback:** operator 0 output is fed back into its own phase input, scaled by FB (0xC0 bits 3–1). FB = 0 disables feedback. Exact feedback gain per FB step is **UNSPECIFIED** (S2 lists the step values as multiples of π in the form π/16 up to 4π in the scale; treat as unconfirmed).
- In OPL2 mode there are no four-operator connections.

---

## 6. Output

- `OplChip::sample()` returns one mono sample.
- The sources give the operator and channel mixing logic in relative terms only. **The absolute output scale (what counts as full-scale, DAC mapping) is UNSPECIFIED** in S1–S6.
- Required by the interface: the value is `f32` in `[-1.0, 1.0]`. The mapping from the chip's internal level to that range is an implementation decision, not a source fact. It must be documented in the implementation, and it must be consistent so that TL and KSL steps remain monotonic.

---

## 7. AdLib instrument (16 bytes)

Source: S4 (SBI block). Offsets within the 16-byte block are inferred from S4's field order (S4 does not state them as offsets).

| Block offset | Target | Operator register | Content |
|---|---|---|---|
| 0 | modulator | 0x20 | AM, VIB, EGT, KSR, MULT |
| 1 | carrier | 0x23 | AM, VIB, EGT, KSR, MULT |
| 2 | modulator | 0x40 | KSL, TL |
| 3 | carrier | 0x43 | KSL, TL |
| 4 | modulator | 0x60 | AR, DR |
| 5 | carrier | 0x63 | AR, DR |
| 6 | modulator | 0x80 | SL, RR |
| 7 | carrier | 0x83 | SL, RR |
| 8 | modulator | 0xE0 | WS |
| 9 | carrier | 0xE3 | WS |
| 10 | channel | 0xC0 | FB (bits 3–1), CNT (bit 0) |
| 11–15 | none | none | padding |

Notes:

- **Byte 10** is the feedback/connection byte. It is shared by the channel, not per-operator. Its bit layout is the 0xC0 layout in section 2.2.
- **Bytes 11–15** are padding in the base format. S4 notes that SBTimbre reuses them for drum data. That is a non-standard extension and is not part of the base layout.
- S4 documents some file variants with 51 instead of 52 total bytes. Do not depend on the padding bytes.
- S5 uses a different layout (16-bit fields, modulator block then carrier block, connection flag inside each operator block). Do not mix the two layouts. This spec follows S4.

---

## 8. AdLib sound-effect playback

Source: S6.

- Sound effects are a byte sequence played at a **constant 140 Hz tick**. 140 Hz divides 280, 560 and 700 Hz evenly (see section 9).
- **Note byte = 0:** key-off. The key-on bit (0xB0 bit 5) is cleared. The block is left unchanged.
- **Non-zero note byte:** the sources write it to the pitch register only; they do not state that the byte is an F-number or describe its bit layout. **UNSPECIFIED** (section 12). Block comes from a separate octave value stored with the instrument, according to S6.
- When a note is started from off, S6 says the key-on bit is set together with the block.
- S6 notes its pseudocode is simplified and does not match the games exactly. The games write to the chip only when a value changes. Whether our implementation should do the same is **UNSPECIFIED**.
- The voice and mode bytes of the instrument are marked unknown in S6 and apply to another engine (Muse) only.

---

## 9. IMF format

Source: S3.

- Each packet is 4 bytes: `[register: u8][value: u8][delay: u16 little-endian]`.
- The register/value pair is written to the OPL register. Then the chip advances by `delay` units.
- **Delay unit:** the delay counts cycles at the file's rate. The rate is not stored in the file. At 700 Hz, 700 units = 1 second. Wolfenstein 3-D is in the 700 Hz group (S3). Other known rates are 560 Hz and 280 Hz.
- **Delay 0:** the next packet is processed immediately.
- **File types:**
  - Type-0: raw packets from the start of the file to end-of-file. No header.
  - Type-1: a 16-bit length prefix (little-endian per S3's packet convention, see note), then that many bytes of packet data. Trailing bytes after that are not packet data.
- **Termination:** Type-0 ends at end-of-file. Type-1 ends after the length-prefixed bytes. S3 does **not** describe an in-stream end marker or zero-length terminator packet. Treat end-of-file (or the declared length) as the end.
- Note: S3 says the Type-1 length field covers only the bytes after the field itself, so it is usually file size minus 2.
- Note: S3 says Type-0 files usually begin with two zero bytes, which is a heuristic and not a guarantee.

For Wolfenstein-style playback the implementer should use 700 Hz as the default rate, and convert delay units to samples as `delay_units × R / 700`.

---

## 10. Interface contract (Rust signatures)

```rust
pub struct OplChip { /* private */ }

impl OplChip {
    pub fn new(sample_rate: u32) -> Self;
    pub fn write(&mut self, register: u8, value: u8);
    pub fn sample(&mut self) -> f32;
}
```

Behaviour of `sample()`:

- Returns exactly one mono sample per call, at the sample rate given to `new`.
- Returned value is `f32` in `[-1.0, 1.0]` (section 6).
- Advances all operator phase accumulators, envelopes and LFOs by one output sample.
- Does not block and does not allocate per call.

Behaviour of `write()`: writes a register. Register addresses are as in section 2. Writes to unsupported registers are accepted and ignored unless they affect playback (e.g. register 0x01 bit 5 affects waveform select).

---

## 11. Test vectors (derivable from section 3 and 2.2)

Use the formula in section 3.2 and the native rate 49716 Hz.

1. **Frequency of channel 0 with FNUM 0x16B, block 4.**
   - Writes: `0xA0 ← 0x6B`; `0xB0 ← 0x31` (KON = 1, BLOCK = 4 → 0x10, FNUM hi = 1 → 0x01, total 0x31).
   - f = 363 × 49716 × 2^(4−20) = 18,046,908 / 65,536 ≈ **275.37 Hz**.
   - Phase advance per output sample at rate R: 275.37 / R cycles. At R = 49716 this is ≈ 0.0055389 cycles per sample (= 363 / 65536).
2. **Same channel, modulator MULT index 0 (×0.5).** f_op ≈ **137.69 Hz**.
3. **Same channel, carrier MULT index 1 (×1).** f_op = 275.37 Hz.
4. **FNUM 0, block 0.** f = 0 Hz. Phase advance 0.
5. **FNUM 1023, block 7 (maximum).** f = 1023 × 49716 / 8192 ≈ **6209 Hz**.
6. **FNUM 1023, block 0 (lowest non-zero frequency in the range of block 0 max).** f = 1023 × 49716 / 2^20 ≈ **48.5 Hz**. (FNUM 1 at block 0 gives ≈ 0.047 Hz.)
7. **Doubling:** for a fixed FNUM, changing BLOCK from 4 to 5 doubles the frequency.
8. **Clock:** 14318180 / 4 / 72 = 49715.9 Hz, rounded to 49716 Hz.
9. **IMF timing:** at 700 Hz, a delay of 700 = 1.0 s; a delay of 5 = 1/140 s (S3). At output rate R, a delay of d = d × R / 700 samples.
10. **AdLib effect tick:** at 140 Hz, a 140-tick effect lasts 1 s.
11. **Instrument block:** byte 0 → register 0x20 (modulator), byte 1 → 0x23 (carrier), byte 10 → 0xC0.

---

## 12. UNSPECIFIED and uncertain

**UNSPECIFIED (not defined by any source read):**

1. **Envelope rate tables.** The actual attack, decay and release times for each rate value, and the key-scale rate formula. S1 and S2 describe direction only ("higher is faster"). Lee's document, which has the tables, could not be fetched (HTTP 403).
2. **LFO rates** for AM and VIB.
3. **Output amplitude scale** and the mapping to f32 `[-1, 1]`.
4. **Waveform sample shapes** (half-sine, absolute sine, pulse-sine) beyond their names.
5. **Feedback gain** for each FB value (S2 gives the scale only as a list of multiples of π, not as a verified table).
6. **Phase accumulator width** and the rounding of phase increments. Section 3.3 gives the mathematical increment only.
7. **Non-zero AdLib effect note byte:** bit layout, F-number and block mapping (S6 explicitly leaves this undefined).
8. **Sound-effect channel allocation.** S6 says any of nine channels works; games use channel 0.
9. **Playback write policy** for effects (write only on change vs every tick). S6 says it is simplified.
10. **IMF in-stream terminator.** None documented (S3).
11. **Channel offsets for channels 1–8.** Only channel 0 is in the sources read.
12. **Test-register bits** other than the waveform-enable bit 5 of 0x01.
13. **Rhythm mode** (0xBD bit 5) behaviour in detail.

**Uncertain (sources conflict or are single-source):**

1. **Frequency formula direction.** S2 has the exponent sign reversed (typo). This spec uses the S1 direction and the block-0 ≈ 48.5 Hz check.
2. **KSL dB values.** S1 and S2 agree (1 = 3 dB, 2 = 1.5 dB, 3 = 6 dB), but both are secondary summaries. Verify against the datasheet.
3. **MULT table indices 11, 13, 15.** S1 gives 10, 12, 15. Verify.
4. **WS field width.** S1's summary also mentions bits 2–0 for waveform select in one place; S2 and the 2-bit OPL2 description use bits 1–0. This spec uses bits 1–0.
5. **16-byte instrument offsets.** S4 does not state offsets; they are inferred from field order. S5 contradicts the layout (different format, 16-bit fields). Byte offsets in section 7 should be verified against an SBI sample file or the datasheet.
6. **Type-1 IMF length byte order.** S3 says the length prefix is 16-bit; byte order is not explicitly stated for the Type-1 prefix. This spec assumes little-endian, matching the packet delay.
7. **Sustain-level top value.** S1 says the maximum SL is a special near-silent case (about −93 dB). Exact value not verified.
8. **Operator-to-channel offset table** beyond channel 0 is not verified.
9. **KSR and EGT interaction** and whether EGT applies only to the sustain stage (S1 says it does; not cross-checked).

Only the datasheet or Lee's document would settle items 1, 2, 4, 5 and 6 under UNSPECIFIED above. Neither was readable in this stage.

## Nine-channel playback

The melodic channel register ranges and the two operator slots per channel now follow the [Yamaha YM3812 application manual](https://c64.xentax.com/media/Yamaha_YM3812_Application_Manual.pdf#page=10). The original one-channel envelope and operator calculations are reused for each melodic channel. Wolfenstein 3-D's tested WL6 archive uses melodic mode. Dedicated rhythm instruments and chip-exact envelope tables are outside the current implementation.
