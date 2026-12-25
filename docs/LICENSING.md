# Licens og juridisk status

Status: **arbejdsnote, ikke juridisk rådgivning.** Dato: 2026-12-23. Ingen jurist har gennemgået den.

## 1. Hvad projektet er

- BevyWolf er en Rust/Bevy-port af spillets regler og formater. Det er ikke en kildekodeport af id Software's C-kode. Vi har ikke oversat filerne `WL_*.C` eller `ID_*.C` linje for linje.
- Projektet bygger på [WolfSharp](https://github.com/BenMcLean/WolfSharp) (GPL-3.0). WolfSharp beskriver sig selv som en re-implementering, der bruger den originale kildekode som reference, med "only small snippets" direkte kopieret.
- Spildata ligger ikke i repoet. Det er brugerens egne filer. Det eneste, der eventuelt kan bundles, er shareware-episoden, som id/Apogee har udgivet med shareware-tilladelse fra 1992.

**Ikke verificeret endnu:** om der er kopieret id-kode i vores egen Rust-kode. Det er en antagelse, ikke en kontrol.

## 2. Kilder og deres status

| Kilde | Hvad den siger | Vurdering |
|---|---|---|
| [id-Software/wolf3d, LICENSE.DOC](https://github.com/id-Software/wolf3d/blob/master/WOLFSRC/README/LICENSE.DOC) (2012) | *Limited Use*: kun uddannelsesbrug, ingen kopiering eller videregivelse, intet kommercielt | Den gældende licensfil i den udgivelse. Ikke GPL. |
| [Carmacks note i iOS-udgivelsen, 2009](https://github.com/id-Software/Wolf3D-iOS/blob/master/wolf3d/readme_iWolf.txt) | Originalkoden er senere udgivet under GPL | Udtalelse fra tidligere teknikdirektør, ikke en licensfil. Omstridt. |
| [Wikipedia](https://en.wikipedia.org/wiki/Wolfenstein_3D) | GPL-2.0-or-later-udgivelse 2014 (Flat Rock Software) | Ikke verificeret af primær kilde. |
| [Intenseflow/Wolf4SDL](https://github.com/fabiangreffrath/intenseflow) | Koden kan bruges "at your choice" under license-id.txt eller GPL | Forfatterens påstand. Ikke en tilladelse fra id. |
| [ReflectionHLE](https://github.com/ReflectionHLE/ReflectionHLE) | Egne porte under GPLv2+ | Tredjepart. Ikke en tilladelse fra id. |
| Bethesda/ZeniMax | Ingen offentlig udtalelse om fan-porte fundet | Ingen tilladelse kendt. |
| Varemærke "Wolfenstein" | Ejes af ZeniMax/id | Gælder navn og brand, uafhængigt af kodelicensen. |

## 3. Vores grundlag, som det er i dag

1. WolfSharps tilgang: en re-implementering skrevet ud fra spillets adfærd, med små uddrag fra kildekoden.
2. Carmacks offentlige udtalelse om GPL for originalkoden (2009).
3. Spildata og shareware-episoden, som brugeren selv skaffer eller som er udgivet med shareware-tilladelse.

**Det, der ikke er løst:**
- id's egen licensfil fra 2012 siger *Limited Use*. Vi har ingen skriftlig tilladelse, der siger andet.
- Carmacks udtalelse og GPL-udgivelsen er omstridt.
- Varemærkeforholdet er ikke afklaret.

## 4. Konsekvenser for vores valg

- **Repoet er offentligt** på GitHub efter projektejerens beslutning i december 2026. De åbne forhold i afsnit 3 er ikke løst af den grund.
- **Navnet** er nu `BevyWolf`. Det indeholder stadig "Wolf", så varemærkeproblemet består.
- **Copyright-linjen i `LICENSE`** er rettet til "Copyright (C) 2026 Kasper Olesen and Claude" (besluttet af projektets ejer). Den erstatter linjen kopieret fra WolfSharp. Vores kode har en tydelig attribution til WolfSharp i `lib.rs` og i denne fil.
- **Vi bruger ikke id's kode direkte i det offentlige repo**, og det skal fortsat være sådan, indtil vi har en klar tilladelse eller en verificeret clean-room-proces.

## 5. Fjernelsesforpligtelse (udkast, skal godkendes af projektets ejer)

Hvis id Software, ZeniMax/Bethesda eller deres rettighedshavere fremsætter krav mod projektet, gør vi følgende:
1. Det offentlige repo og den omtvistede kode fjernes hurtigst muligt.
2. Projektet suspenderes, indtil forholdet er afklaret.
3. Henvendelser besvares uden unødig forsinkelse.
4. Vi kontakter rettighedshaverne, hvis det er muligt, og tilbyder at rette det, de kræver.

## 6. Hvad der ikke er gjort

- Der er ikke kontaktet id Software eller Bethesda.
- Der er ikke gennemført en juridisk vurdering.
- Der er ikke gennemført en kontrol af, at vores Rust-kode er fri for id-kode.
- Ingen af disse kilder er verificeret af primær kilde, ud over id's egen licensfil.

## 7. Clean-room-proces (gælder fra 2026-12-24)

Reglen for alle nye og ændrede dele af `wolf-core` og `src/`:

**Tilladte kilder**
- Spillets dataformater og adfærd, observeret i spillet selv og beskrevet i formatdokumentation.
- Yamaha YM3812/OPL2-registerkortet og datablade for lydchippen.
- SDL's offentlige dokumentation og API (lydstrømme, resampling, callbacks). Vi bygger lyd efter SDL's model, ikke efter kode.
- WolfSharp og WolfSharp-WebXR (GPL-3.0-or-later), som vi allerede bygger videre på og attribuerer.

**Ikke tilladte kilder**
- id Softwares originale kildekode (`WL_*.C`, `ID_*.C` og lignende).
- Kildekoden i Wolf4SDL og andre C-porte af id's kode, herunder deres `id_sd.c`. Det er GPL-afledt id-kode, og at bygge på den flytter problemet i stedet for at løse det.

**Kommentarer i koden**
- Kommentarer må ikke henvise til id's filer eller funktionsnavne. De skal beskrive adfærden eller den offentlige kilde.

**Status**
- Kommentarerne i `wolf-core` er renset for henvisninger til id's kildefiler.
- OPL2-kernen (`opl.rs`) og lydrenderingen (`render.rs`) er skrevet om efter to-trins-processen:
  1. Specifikationen `docs/OPL2-SPEC.md` er skrevet af en agent ud fra offentlige kilder (listet i specifikationen), uden at læse den gamle kode.
  2. Implementeringen er skrevet af en ny agent, som kun læste specifikationen. Den gamle `opl.rs`/`audio.rs` blev ikke brugt.
- `audio.rs` beholder kun format-parsere (AUDIOHED/AUDIOT, IMF) og kalder `render.rs` til syntesen.
- Specifikationen har huller (envelope-rater, LFO-rater, amplitudeskala). De er udfyldt med projektvalg, som er markeret i `opl.rs` med "project choice". Lyden er derfor en tilnærmelse, ikke en kopi af chippen.
- `vga.rs` (billeder, skrifter og statuslinje) er skrevet efter ModdingWikis beskrivelse af formatet og kontrolleret mod spillets egne filer.
- `builtin.rs` (hvilke koder på kortet og hvilke billeder der hører sammen) bygger på WolfSharps definitionsfiler og på at se på billederne i `VSWAP`. Hastigheder og tider er egne valg.
- Brugerfladen i `src/` er skrevet forfra 2026-12-25 oven på `wolf-core`. Ingen C-kilder er brugt.
- Menuskærmenes placeringer, farver og afslutningsreplikker (2026-12-26) følger WolfSharps `WL6.xml`, og opsætningen af "Read This!" i `vga.rs` følger WolfSharps `ArticleLayoutEngine`.
- Der er ikke lavet en uafhængig gennemgang af eksisterende kode. Den står stadig som en åben risiko i afsnit 6.
