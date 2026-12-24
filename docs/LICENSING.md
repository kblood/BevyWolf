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

- **Repoet er privat**, indtil forholdet er afklaret. Offentliggørelse er en beslutning, der skal tages bevidst.
- **Navnet** er nu `BevyWolf`. Det indeholder stadig "Wolf", så varemærkeproblemet består. Mappe, crate-navne (`wolf-bevy`, `wolf-core`) og binær navn er endnu ikke ændret.
- **Copyright-linjen i `LICENSE`** lyder "Copyright (C) 2019-2026 Ben McLean and contributors". Den er kopieret fra WolfSharp. Den skal enten rettes eller tilpasses, så den passer til vores eget ophav. Vores kode bør have en tydelig attribution til WolfSharp.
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
