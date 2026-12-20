# CAP alert fixtures

Twelve real Environment Canada weather alert messages (CAP 1.2 XML), downloaded on 2026-12-20 from the MSC Datamart
archive of 2026-12-19 (`https://dd.weather.gc.ca/20261219/WXO-DD/alerts/cap/...`). They are public data, unchanged, and
exist so the alerts reader can be tested without the network. Spike: `docs/spikes/ec-alerts.md` (task #332).

Licence: *Contains information licenced under the Data Server End-use Licence of Environment and Climate Change Canada.*
(<https://eccc-msc.github.io/open-data/en/licence/>)

| File | What it covers |
|---|---|
| `T_WWCN13_C_CWNT_202612191646_2671266407.cap` | A new alert (`msgType Alert`, no references): blizzard, Moderate, one area |
| `T_WWCN13_C_CWNT_202612192309_1802787871.cap` | A later update of that same blizzard (3 references, severity now Minor) |
| `T_WWCN15_C_CWWG_202612191041_1237065434.cap` | An update with 4 references: snowfall, Minor |
| `T_WWCN16_C_CWHX_202612190318_1286816364.cap` | Winter storm chain, early message: 1 reference, 4 areas, Moderate |
| `T_WWCN16_C_CWHX_202612191950_3002465365.cap` | The same chain 16 hours later: 5 references, **1 area left**, Minor |
| `T_WWCN16_C_CWHX_202612190318_4184830685.cap` | A different chain: `Severe`, 7 areas |
| `T_WDCN16_C_CWHX_202612192018_1727097495.cap` | Coastal flooding, a new alert with 18 areas (the largest, 116 kB) |
| `T_WSCN10_C_CWUL_202612192100_0924606960.cap` | Quebec office: the **French** `info` block comes first, event `météo` |
| `T_WZCN80_C_CWTO_202612191032_3260264989.cap` | Snow squall with four `info` blocks (two per language), 6 references |
| `T_WZCN80_C_CWTO_202612191151_3697067907.cap` | The same snow squall chain an hour later (8 references, Minor) |
| `T_WHCN13_C_CWVR_202612191045_2825231580.cap` | Waterspout, 11 areas (file type prefix `WH`) |
| `T_WOCN12_C_CWNT_202612191041_0679879702.cap` | Blowing snow, 4 references (file type prefix `WO`) |

The two winter storm messages of `CWHX` share the first entry of `<references>` (`urn:oid:2.49.0.1.124.3649889023.2026`), and so
do the two snow squall messages (`...0677502587.2026`), which is how an alert keeps its identity across updates (see the spike document).

No `Cancel` message was found in the 88 messages of that day, so there is no fixture for one. The reader's tests must
build a cancel from an existing fixture by changing `msgType`.
