# Frozen evaluation set

Select the first eligible UUID per category in local AirQA upstream test_data order, single, eval_string_exact_match, UUID >= 9, downloaded PDF. Exclude manifest PDFs and UUIDs or papers in 031-bge-expanded checkpoint or scored runs. Compare with 035–039 control logs. Chosen before implementation.

| Category | Question UUID | PDF |
|---|---|---|
| Metadata | ab369ade-a399-5f3a-82ba-13c02f4a91a7 | ae9b4a06-0642-5512-9150-656cf166c470 |
| Table | b91a8c27-fa71-5ff7-a867-b58985276991 | fdfd844d-b6a6-5bbc-8ca2-740d4f7e8562 |
| Image | ba924c39-78a1-5236-8861-cd718dfc4c9a | 167f62e8-ba35-5166-b85d-8934f1967849 |

Run one fresh chat per PDF via Playwright, original question and answer format, 150 s per turn. Pin Super and BGE as in 039. Score after responses, strip app citation markers, retain failures in denominator. No reference data in requests. Small diagnostic sample only.
