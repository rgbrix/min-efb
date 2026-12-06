# Min EFB – regler for agenter

Formål: privat VFR-EFB for Rene (Belgien + Danmark). Supplement til SkyDemon, aldrig primær navigation.
Privat: ingen deling, ingen App Store, ingen betaling. Appen ligger på GitHub Pages bag en simpel adgangsport.
Plan: "EFB-udfordrer til SkyDemon — byggeplan", fanen "Personlig version" (Claude Doc).

## Struktur
- `pipeline/` Python (kun standardbiblioteket): henter openAIP for BE + DK, normaliserer, validerer, skriver `web/public/data/*.geojson` + `meta.json`. Kører i GitHub Actions med secret `OPENAIP_API_KEY`.
- `web/` Vite + TypeScript + MapLibre GL JS + PMTiles, PWA med offline-cache.
- `core/` Rust → WASM (aerocore): luftrum i 3D, afstand til grænse. Senere rute, navlog, profil og advarsler. Bygges i CI med wasm-bindgen til `web/src/core-pkg/`.
- `docs/` datakilder, beslutninger, testplan.
- `.github/workflows/deploy.yml` henter data og grundkort, bygger og udgiver. Kører ved push, manuelt og hver mandag.

## Regler
- Al navigationslogik flyttes til `core/`, når den findes. `web/` regner aldrig selv på ruter eller advarsler.
- Test først. Golden tests i `core/tests/golden/` skrives af Rene ud fra eAIP; ændr dem aldrig uden hans OK.
- Højder har altid enhed og reference (ft AMSL, ft AGL, FL). Filtre er konservative: vis hellere for meget end for lidt.
- Hvert dataobjekt har `source`, `license`, `fetchedAt`.
- Manglende eller forældede data vises som rød status. Aldrig stille fejl. Pipeline fejler hellere end at udgive tom data.
- AI-tekst vises ved siden af rå tekst og mærkes "AI". AI giver aldrig go/no-go.
- Efter hver opgave: forklar på dansk, hvad der er ændret, og præcis hvordan Rene tester det.

## Sprints
1. Kort: luftrum BE + DK, højdefilter, flyvepladser, VRP, GPS, offline ✅ (dec 2026)
2. Kerne i Rust + 28 golden tests ✅ (kerne og testkørsel dec 2026; QA-rettelser 6. dec; punkterne venter på Renes eAIP-tjek)
3. Rute og navlog
4. Profil og W&B
5. Briefing (METAR/TAF, NOTAM-indsæt, AI-forklaring)
6. iPad i luften (advarsler, sporlog, GPX)
