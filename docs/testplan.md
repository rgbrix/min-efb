# Testplan

## Automatisk ved hvert byg (GitHub Actions)
1. `pipeline/test_fetch_openaip.py` – normalisering af openAIP-data.
2. `cargo test --lib --test properties` – kernens enheds- og egenskabstests (proptest).
3. `cargo test --test golden` – golden tests mod de friske data. Rapporten ligger i byggets oversigt (Actions → seneste kørsel → Summary) og i appen under **Om**.
4. Fejler et bekræftet golden-punkt, stopper udgivelsen. Den forrige version bliver liggende.
5. Udgivelsen stopper også, hvis: et golden-luftrum ikke findes i data; kernen springer et luftrum over; kortfilterets højder (loFt/hiFt) ikke dækker kernens konservative grænser; mere end 5 luftrum pr. land har ødelagt geometri; eller antallet af luftrum pr. land ændrer sig over 15 % mod sidste udgivelse (kør da workflowet manuelt med `allow_count_change`, når du har tjekket, at ændringen er ægte).

## Status i appen
Bundlinjen samler alle problemer. Rød (og rødt banner "BRUG IKKE APPEN") ved: kerne ikke indlæst, ingen data, data over 28 dage, kerne og data uenige om antal, golden-fejl. Gul ved: ubekræftede golden-punkter, luftrum udeladt pga. kildefejl, grænser der mangler i kilden.

## Golden tests – sådan udfylder Rene dem
Fil: `core/tests/golden/points.json`. For hvert punkt:
1. Find luftrummet i eAIP (BE: skeyes eAIP, ENR 2.1 / AD 2.17; DK: Naviair AIP, ENR 2.1 / AD 2.17).
2. Afgør, om positionen i den angivne højde (ft AMSL) ligger **inde** eller **ude**.
3. `"proposed"` viser, hvad geometrien i openAIP-data peger på. Det er ikke facit – tjek selv.
4. Sæt `"expected": "inside"` eller `"outside"`, `"eaip_ref"` (fx `"EBBL AD 2.17, AIRAC 2513"`) og `"verified_by": "Rene"`.
5. Flyt gerne punkter tættere på grænser – det er dér, fejl gemmer sig.

Regler: `inside` består, hvis kernen siger inside eller possible. `outside` består, hvis kernen siger outside (possible noteres som konservativ).
Agenter må aldrig ændre et udfyldt punkt uden Renes OK.
