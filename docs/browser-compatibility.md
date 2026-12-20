# Public page checks on 20 December 2026

The [native browser](browser.md) visited the same [240 addresses and searches](../tools/web/cases.py) in two disposable 128 MiB QEMU guests with WHPX and e1000 networking. Each run used one live session with a fresh page process on navigation. The browser connected automatically. No host browser, existing account, saved profile or user disk was attached.

## Measurements

| Measurement | [Earlier build](https://github.com/E91A/Lumen/commit/6602ba1dc132704dc09fd20a3f0eeb4ae960a138) | Updated browser |
| --- | ---: | ---: |
| Visits with first content, including partial layouts and graphics | 206 | 208 |
| Median time to first content on 205 matching visits | 649 ms | 595 ms |
| Median peak page memory on the same visits | 7,172 KiB | 8,124 KiB |
| Visits that retried with scripts disabled | 3 | 0 |
| Page processes stopped without recovery | 1 | 0 |
| MDN interaction checks with a changed frame | 25/25 | 25/25 |

The [observer](../tools/web/measure.py) samples the guest log after Enter at roughly 40 ms intervals. First content means that a frame reported text, an image, a field or a drawn shape. Scripts, styles and images may still be loading. Memory is the highest reported page allocation during the visit. It excludes other OS allocations, the network pool and the host. Live responses, timing and concurrent test workloads varied. These are single passes over a selected sample.

The later run reported 164 content frames without a cutoff, 41 partial layouts, 6 text views, 5 summaries, 2 image-only views and 1 shape-only view. Eight addresses returned verification challenges, six returned other HTTP refusals, three failed TLS and four had DNS, redirect, media type or connection errors. No survey wait timed out. The tracker filter reported 11 blocks on 10 visits. A separate offline network test checked that submitting ten blocked addresses emitted no Ethernet frames.

## Visual and interaction checks

The review covered all 240 opening captures and 25 after-input captures. The [input checks](../tools/web/actions.py) exercised public MDN examples including a shopping list, a number game, dialogs, popovers, data fetching, resizing, form validation, slots and custom elements. A changed frame alone cannot establish that the whole application works. For example, the element details example still had overlapping content.

| Site | Observed behavior |
| --- | --- |
| Facebook | The signed-out French cookie dialog rendered with three stylesheets, 68 scripts and 14 image draws. In a separate check, expanding a disclosure increased the number of interactive targets from 18 to 24 and showed more text. No consent selection, account login or feed was tested. |
| G2G | Both hostnames reached the HTTPS marketplace. The 1920 × 1080 light view showed the logo, banner, gradient, search field, suggestions and four service icons. The search shortcut opened an editable dialog. Typing and five close and reopen cycles worked. The region menu filtered languages and displayed a French selection. The initial page remained English even with French requested. This survey preceded the one-time language control. The full page exceeded the layout budget. |
| Elitepvpers | Both hostnames returned a verification challenge. The keyword search returned links to the forum. The forum layout could not be evaluated. |
| Smaller sites | Nexus Mods, Lutris, the RuneScape wikis, Godot Forum and Lobsters showed recognizable content. ModDB and Steam lacked important styling. Pouët presented a mostly empty initial viewport. Gameforge and GameBanana fell back to summaries. |
| Other applications | Svelte’s homepage regressed to the site’s error view while the guide remained readable. GitHub showed a poorly laid out menu. OpenStreetMap lacked map tiles. A rendered error screen can still register as content. |

The large application pages used more memory than the median. Facebook peaked at 46,080 KiB. G2G peaked at 58,684 KiB and its www address at 58,940 KiB, compared with 12,100 KiB for the earlier, less interactive www page. The earlier bare domain failed on a redirect. The updated browser retained up to 14 G2G modules and drew 41 images in the windowed view. The software emulator also rendered the www page, but a separate bare-domain run under load triggered the script watchdog and recovered in static mode. Repeating the bare-domain visit without other guests reached first content in 13.2 seconds and ran 14 modules without a script timeout.

## Follow-up checks

- G2G’s Save control now opens a Lumen confirmation for French with US and USD unchanged. A 1920 × 1080 QEMU guest completed the approved reload and a second ordinary refresh. Both showed the English homepage. G2G returned English in its page data even when sent the regional preference. The tests did not send a device or sign-in cookie.
- Svelte’s homepage went from the application’s error screen with 16 targets to 120 targets and seven image draws after the browser exposed caption metadata. At an 882-pixel content width the illustration still overlapped some of the heading. The guide remained readable.
- OpenStreetMap drew its navigation controls and scale after the message port and worker changes. Map tiles were still missing.

## Reproduction

From a [prepared checkout](development.md), the following commands build an instrumented image and contact public sites. The first survey uses the default window and includes the MDN interactions. The second uses a maximized light window and requests French. The last command restores the release images.

```powershell
python tools/build.py
python tools/build.py --quick --trace-apps
python tools/browser_matrix.py --live --accel whpx
python tools/browser_matrix.py --live --accel whpx --desktop --french --case facebook --case g2g --case g2g-www --case elitepvpers-root
python tools/build.py
```

The [survey tool](../tools/browser_matrix.py) writes a local HTML gallery, JSON report and PNG captures to `out`. The two windowed surveys started at 01:07 and 10:06 UTC. Their instrumented ISO SHA-256 values were `b865e1a7e5a5b483dabc20dcf2c8550e6e8e4e16d120fe79f9ad47bc419eb95d` and `65704e0122b8089a54bce1cbf2afc21667a189b5d853857b62bb16853a8bacf1`. The [15 December visual review](browser-results.md) used a smaller set and different measures.
