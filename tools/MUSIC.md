# Local music diagnostics

## C64 continuity experiment

The Lemmings 2 experiment started from tracker events and auditioned the
result with reSID. BevyWolf already has a comparable source in the IMF
register stream. This experiment gives bass and melody a stronger preference
for their previous OPL channel, lets the bass follow that channel across its
pitch cutoff, and fills the bass slot before allocating the third SID voice.
The third voice still takes percussion and can be interrupted by effects.

Build a separate candidate with the same local game files. In PowerShell:

    $env:BEVYWOLF_SID_CONTINUITY = '1'
    python c64/build.py --data amiga/assets --build-dir c64/build/continuity
    Remove-Item Env:BEVYWOLF_SID_CONTINUITY
    python tools/music-audit.py --compare-c64 c64/build c64/build/continuity --track 3

The candidate built in both cartridge formats with all 27 tracks. Music data
fell from 59,535 to 53,179 bytes. On E1M1, one-frame segments fell from 269 to
219 and octave jumps from 899 to 804. Close matches fell from 644 to 581 on
E1M1, from 183 to 160 on the title, and from 341 to 246 in the menu. The
second floor changed from 428 to 430. The stronger preference trades busy
voice switching for fewer preserved attacks. It remains optional pending
listening and a narrower experiment. For listening, load the candidate CRT
in VICE with reSID and use the same SID model and settings for both builds.

### Applying the workflow to the format tools

For SID, use the matcher to rank passages, then use a VICE register capture
to check gate changes and interruptions during actual playback. The
PSID input to Bevy Retro's `sid2notes` cannot open BevyWolf's cartridge directly.
A register-log input would let the same diagnostics work with game captures.

For MOD, `mod-audit.rs` now reports attacks per channel and rows with at
least three attacks. Those rows are candidates for reviewing which lines
to keep when reducing to two or three voices. The counts measure written
attacks, not sustained overlap. Tracker flow commands can shift timestamps,
so use playback timing before pairing those passages with SID output.

## Rust matcher for C64

`music-match.rs` reads the local WL6 IMF data and the C64 converter output
directly. It pairs each source and converted event at most once. Both passes
rank candidates using onset, pitch and duration together. That can yield
slightly different totals from the Python report, so use the same matcher
on both sides of a comparison.

    rustc --edition 2024 -O tools/music-match.rs -o dist/music-match
    dist/music-match amiga/assets c64/build 3

Track 3 is E1M1. The report groups possible timing shifts, octave shifts,
nearby pitches and shortened notes into review windows. In a crowded
passage a possible correspondence needs to be checked before being used as
a correction. The tool currently measures converter output and does not
apply edits.

## Python reports

Run `python tools/music-audit.py` from the BevyWolf repository. It reads the
existing C64 cartridge data, A500 and A1200 music builds, and your WL6 audio
files in `amiga/assets`. It prints totals and two-second windows to review.
C64 track 03 and Paula track 4 both refer to E1M1.

The comparison matches by time and pitch, with one converted segment per
source note. The window allows 21 ms early through 81 ms late and up to 50
cents of pitch difference. The C64 estimate uses PAL SID pitch words and
the OPL carrier multiplier. SID noise is excluded. Repeated segments,
intended transposition, and altered arrangements can all produce unmatched
events. This is a conservative matching heuristic and does not simulate
effects interrupting music or measure the recorded sound.

A second pass considers only unmatched events. It looks up to 180 ms on
either side of each onset for the same pitch, a shift of one or two octaves,
or a nearby pitch up to two semitones away. It ranks candidates by onset,
pitch and duration and pairs each event at most once. These are possible
correspondences. In dense passages, different musical lines can fit the
same criteria. The first-pass totals stay separate for before/after comparisons.

To compare two conversions of the same C64 data set, keep each build's
`cart.bin` and `data.inc` together and run:

    python tools/music-audit.py --compare-c64 path/to/before path/to/after --track 3

The report prints each build's diagnostics and the changes in close matches,
possible matches, unmatched events and large duration errors. Use the same
source edition in both builds. Assess proposed converter settings on several
tracks and listen to shortlisted candidates. Maximising match counts can
reward very short notes at the expense of an audible musical line.

For four-channel ProTracker MOD files, compile
`rustc --edition 2024 tools/mod-audit.rs -o dist/mod-audit` and pass a local
MOD file. The report flags pattern commands that can change the playback
timeline. Use the file's opening comments for scope and arguments.

For Standard MIDI Files, compile
`rustc --edition 2024 tools/midi-audit.rs -o dist/midi-audit` and pass a local
MID file. It supports SMF 0 and 1, tempo maps and SMPTE timing, and reports
key-down durations and suspicious windows. Sustain and instrument envelopes
are outside this timing report. DOS IMF is an OPL register stream and uses
the separate decoder in `music-audit.py`.

Use the reports to pick passages for listening and manual editing in the
original tool for each format. The diagnostics do not rewrite music.
