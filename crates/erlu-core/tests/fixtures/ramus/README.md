# Ramus import controls

| Archive | Model | Expected source objects | Ramus drawings |
| --- | --- | --- | --- |
| [enterprise.rsf](enterprise.rsf) | Enterprise activity | [8 sheets, 24 blocks, 221 drawn sectors, 105 omitted sectors](enterprise.expected.json) | [Context](ramus-png/sheet-3.png), [Enterprise activity](ramus-png/sheet-79.png), [Administrative processes](ramus-png/sheet-80.png), [Tactical management](ramus-png/sheet-85.png), [Economic management](ramus-png/sheet-86.png), [Finance management](ramus-png/sheet-90.png), [Support processes](ramus-png/sheet-96.png), [Basic processes](ramus-png/sheet-102.png) |
| [two-models.rsf](two-models.rsf) | Enterprise activity | [Same inventory](enterprise.expected.json) | Same eight PNGs, byte-for-byte identical after reopening the multi-model archive in Ramus |
| [two-models.rsf](two-models.rsf) | Контроль поставки | [1 sheet, 1 block](supply.expected.json) | [Context](ramus-png/sheet-819.png) |
| [truncated.rsf](truncated.rsf) | Unreadable | First 100 bytes of enterprise.rsf. Opening must report a read error and preserve the current document. | No readable sheet |

The original English archive comes from the [Ramus distribution](https://github.com/Vitaliy-Yakovchuk/ramus/blob/209dd812c4de75e429e65058ff3479a5eef48c1e/dest/doc/en/Enterprise%20activity.rsf).
The accompanying [Ramus license](LICENSE-Ramus) is included with the fixture. The original archive SHA-256 is `de41a20a2b235f80ead16d659b38b2ff63ac70a3d831502966ce0f2a209a5a17`.
The second archive was saved by Ramus after adding a second IDEF0 model and the function “Проверить поставку”. All nine reference images were exported by the PNG renderer in [Ramus 2.0](https://github.com/Vitaliy-Yakovchuk/ramus/releases/tag/v2.0), using PIDEF0painter on each decomposed function at 1200 × 900. The filename uses the Ramus ID of the sheet owner.

The JSON inventories use original IDs read from the source tables. Each block row gives its ID, owner and displayed name. Each arrow row gives its sector ID, owner, endpoints, parent sector (or null), effective label and tunnel flags at the start and end. Junction IDs distinguish shared branch points. For instance, on sheet 102 sector 645 inherits “Sold goods” from sector 106 on sheet 79 through crosspoint 54082. The inventory includes nine sectors with tunneled endpoints.

The 105 omitted sectors belong to leaf functions without a drawable decomposition. Each omission must identify the sector and link back to the sheet containing its owner. Geometry, routes and junction positions may change. [Project classifiers](classifiers.expected.json) (13 definitions, 59 items in the English sample), cost and styling are outside the supported transfer. The original PNGs are references for human comparison.

Run `cargo test --locked -p erlu-core --test ramus` to check both archives after an ErLu save/open cycle. The Chromium scenario in [ramus-review.spec.js](../../../../../web/tests/ramus-review.spec.js) exercises model selection, discrepancy navigation, opening a damaged file and offline review.
