# Signed-out browser survey

The [20 December survey](browser-compatibility.md) covers 240 visits, including more games, forums and marketplaces.

The run started on 2026-12-15 at 12:59 UTC. A single 128 MiB QEMU machine used WHPX, an emulated e1000 adapter and the [Lumen browser](browser.md). The instrumented image was built from [2cf46f0](https://github.com/E91A/Lumen/commit/2cf46f0d1e788a363d5c25723c03360781d559f8). It had SHA-256 `4ba40a91968b987d32a2cf4350f23abb030062367de18a4e28b71d7085e743bc`. The VM used temporary live mode. No user disk, browser profile or host JavaScript engine participated.

## Results

A visual review covered 208 opening views and their interaction captures. Entering the address or search started each visit. The browser allowed scripts on 165 pages and external resources on 69 under the site and browser policies. No permission buttons were pressed. The browser retried two visits in static mode. These openings are marked **Static retry**. Tracking protection reported five blocked requests across five visits. These counts exclude resources that were never requested or rejected for other reasons. This is a sample of public pages, including small teaching examples and two keyword searches. It cannot predict how often a random website will work.

| Visual review | Visits | Criterion |
| --- | ---: | --- |
| Readable | 136 | The main content, dialog or intended example could be read or seen. There may be missing elements, incomplete pages or untested controls. |
| Layout issue | 33 | A significant overlap, missing image, contrast issue, broken arrangement or oversized menu interfered with the opening view. |
| Little content | 15 | A shell, error notice, redirect link or nearly empty area took the place of the expected content. |
| Text | 4 | Useful text or search results appeared in text view. |
| Unavailable | 20 | A verification check, network or clock error, server refusal or unsupported response blocked the visit. |
| Stopped | 0 | The page process stopped without a usable fallback. |

The browser reported 139 `content`, 40 `partial`, 7 `challenge`, 6 `http`, 5 `text`, 2 `other`, 2 `summary`, 2 `images`, 2 `tls`, 1 `mime`, 1 `shapes`, 1 `empty`. These states measure what reached the drawing surface. A rendered frame can still have unreadable text or only a navigation bar. The survey recorded no timeouts and no unrecovered page stops across 208 visits.

On [Facebook](https://www.facebook.com/), the first content frame arrived 5.39 seconds after submitting the address. The settled frame showed the site’s signed-out cookie dialog. Lumen reported 68 script executions, 0 missing scripts, 3 stylesheets and 14 raster draws. Estimated peak page-process memory was 47 MiB. This excludes the rest of the system. Neither consent nor sign-in was attempted. Password entry and account sessions are unsupported.

The review found a visible change on 25 of 25 input checks on MDN examples. The review compared the screenshots before and after each action. A changed control does not validate the rest of the site. No real accounts or private data were used.

## Timing and memory

The 136 readable visits with both measurements had a median of 567 ms to first content and 5.82 MiB of peak page-process memory. These numbers include small examples and exclude all visits outside this subset. They do not measure total VM memory, time to load every asset or time to interaction.

| Action | Visits | Median time to first content | Median peak page memory |
| --- | ---: | ---: | ---: |
| Enter on address | 136 | 567 ms | 5.82 MiB |

The first content measurement ends when the renderer reports text, a field, an image or a shape. Measurements include input delivery, guest scheduling and network latency. Host compilation and other guest checks ran during parts of the survey.

## Repeat visits

Among the 192 addresses and searches shared with the [previous run](https://github.com/E91A/Lumen/blob/acd42cab36556bbd4dce712bf01eee1a264e8ab3/docs/browser-results.md), 125 had readable opening views, up from 115. The ten additional readable views included Open Library, itch.io and Mastodon. LibreOffice failed to complete its response. Page updates, network conditions and the timing of requests can influence the comparison. The Valorant website and the French Ministry of Culture site recovered in static mode.

A separate [keyboard fix](https://github.com/E91A/Lumen/commit/12fe39db4ffe097ad20f6d37c9da4565fa0131de) brings an automatically focused field into view when typing. A second 128 MiB live VM ran all 25 interaction checks again and revisited 11 other pages after that change. All 25 examples responded. The Wikipedia field appeared on the first keystroke in a separate input check. See the [timings](performance.md#browser-input) for hardware and software emulation.

## Reproduction

From a prepared [development checkout](development.md), build an instrumented image and run the [live cases](../tools/web/cases.py). These commands overwrite build outputs, contact the listed public sites and send the two search terms. The test uses the browser’s automatic settings. Only public MDN demonstrations receive interactions after navigation. Run the normal build again to restore release images.

```powershell
python tools/build.py
python tools/build.py --quick --trace-apps
python tools/browser_matrix.py --live --accel whpx
```

Add `--case facebook` or repeat `--case` with other test names to narrow the list. The [survey tool](../tools/browser_matrix.py) writes `out/browser-survey.json`, `out/browser-survey.html` and the captures to `out`. This run produced 258 screenshots. Screenshots stay local. The notes below are from this run only. A new run can differ by region, network timing, server policy, website updates or available resources.

## Visit notes

**JS** and **External** indicate which permissions the browser granted on receipt of the website's response. Each resource still has to pass individual checks. **Blocked** counts requests denied by the tracking filter. **Input** indicates a keyboard, pointer or window check after loading. The status column gives the automatic result before visual review.

| Visit | Permissions and checks | Status | Review | Observation |
| --- | --- | --- | --- | --- |
| [facebook](https://www.facebook.com) | JS · External | content | Readable | The French cookie dialog, three-dot menu and two choices appeared automatically. Scrolling was checked separately. No cookie choice or sign-in was submitted. |
| [wikipedia](https://www.wikipedia.org) | JS · External | content | Readable | The globe, wordmark and language links appeared. Arabic letters still lack connected forms. |
| [wikipedia article](https://en.wikipedia.org/wiki/Rust) | JS · External | content | Readable | The Rust article opens with its heading, language link, article tabs, disambiguation note and the start of the contents box. |
| [elitepvpers](https://www.elitepvpers.com) | — | challenge | Unavailable | The domain resolved. The server requested browser verification and returned HTTP 403. |
| Search for “rust language” | — | text | Text | The query “rust language” returned relevant search results with descriptions in text view. |
| [iana](https://www.iana.org) | JS · External | content | Readable | The IANA heading and two information sections are readable. |
| [iana domains](https://www.iana.org/domains/reserved) | JS · External | content | Readable | The page shows its logo, horizontal navigation, heading and reserved domains. |
| [mdn js](https://developer.mozilla.org/en-US/docs/Web/JavaScript) | External | content | Readable | The contents list and article use separate columns. The site header is dark and has low contrast. |
| [mdn list](https://mdn.github.io/learning-area/javascript/apis/document-manipulation/shopping-list-finished.html) | JS · Input | content | Readable | Entering “apples” and activating Add item produced a new row and a Delete button. |
| [mdn guess](https://mdn.github.io/learning-area/javascript/introduction-to-js-1/first-splash/number-guessing-game.html) | JS · Input | content | Readable | The game added 56 to the guess history and showed an error and a hint. |
| [mdn css](https://mdn.github.io/css-examples/flexbox/relationship/flex-layout.html) | JS | content | Readable | Seven boxes wrap into three rows with the final item filling its row. |
| [w3c](https://www.w3.org) | JS | content | Readable | The logo and section links are present. The navigation extends down most of the view. |
| [css](https://www.w3.org/Style/CSS/) | JS | partial | Readable | The header, search box and introduction are distinct. Some letters and separators in the menu still crowd each other. |
| [rust](https://rust-lang.org) | JS | content | Readable | The menu and language picker appear below the logo. The first heading fits near the bottom of the view. |
| [rust book](https://doc.rust-lang.org/book/) | JS | content | Readable | The title, authors and introductory text are legible in dark mode. |
| [python](https://www.python.org) | JS · External | content | Layout issue | The navigation wraps onto two lines and the search controls cover part of the yellow button. |
| [python docs](https://docs.python.org/3/) | JS | content | Readable | Search, version details and documentation links appear with a few stray bullets. |
| [linux](https://www.kernel.org) | JS · External | content | Readable | The logo, site links and the start of the download table are visible. |
| [freebsd](https://www.freebsd.org) | JS · External · Blocked 1 | content | Readable | The banner, logo and download heading appeared. The footer showed one blocked request. |
| [qemu](https://www.qemu.org) | JS · External | content | Layout issue | The red navigation panel fills most of the opening view. The top of a virtual machine screenshot appears below it. |
| [mozilla](https://www.mozilla.org) | JS · External | content | Readable | The locale selector heading and site navigation appear with large vertical gaps. |
| [github](https://github.com) | JS · External | partial | Layout issue | The announcement and navigation now lead into a visible Products list. The open menu, tight spacing and low-contrast links take over the view. |
| [hacker news](https://news.ycombinator.com) | JS | content | Readable | The numbered article list, orange navigation bar and metadata rows line up. |
| [duckduckgo](https://duckduckgo.com) | JS · External | content | Readable | The homepage kept its logo, search field and links after scripts ran. Keyword searches use the separate Lite endpoint. |
| [google](https://www.google.com) | JS | content | Readable | The wordmark, query field, account link and French buttons appear. The buttons span the width of the query field. |
| [stackoverflow](https://stackoverflow.com) | — | challenge | Unavailable | The server requested browser verification with HTTP 403. |
| [react](https://react.dev) | JS | partial | Readable | The title, introduction and buttons remain visible after scripts run. The browser marks the result as partial. |
| [vue](https://vuejs.org) | JS | content | Readable | The headline, navigation and actions are readable. The browser title says 404 even though the homepage is visible. |
| [svelte](https://svelte.dev) | JS | content | Readable | The navigation, two-line headline and Get Started link appear beside the large conveyor artwork. |
| [webdev](https://web.dev) | External | content | Readable | The navigation fits in one row. The site announcement, its link and an illustration appear below the banner. |
| [project gutenberg](https://www.gutenberg.org) | JS | content | Readable | Navigation, title and introduction are readable. Search controls overlap slightly. |
| [mit](https://www.mit.edu) | JS | content | Readable | The opening story is readable. There is a faint overlaid label inside the search box and only alt text for the illustration. |
| [wiktionary](https://www.wiktionary.org) | JS | content | Readable | The wordmark, tile graphic and language links appear. Arabic shaping is incomplete. |
| [debian](https://www.debian.org) | JS | partial | Layout issue | The logo, site links and search appear above an empty blue band and the top of a section heading. |
| [http](https://www.rfc-editor.org/rfc/rfc9110.html) | JS | partial | Readable | The RFC metadata and contents control are visible. The very long specification is cut off. |
| [mdn grid](https://mdn.github.io/css-examples/flexbox/relationship/grid-layout.html) | JS | content | Readable | The example forms three equal columns. The seventh item keeps one column on its own row. |
| Search for “elitepvpers” | — | text | Text | Keyword search returned the forum home page as its first result. Opening the domain requires verification. |
| [wikipedia fr](https://fr.wikipedia.org/wiki/Paris) | JS · External | partial | Readable | The Paris heading, tabs, coordinates and part of the city information box appeared. The box is cramped and the long page is incomplete. |
| [gnu](https://www.gnu.org) | — | other | Unavailable | The site refused the connection on this visit. |
| [openbsd](https://www.openbsd.org) | JS | content | Readable | The navigation and release information appear in two readable columns. |
| [netsurf](https://www.netsurf-browser.org) | — | content | Readable | The project logo, site navigation and development links are readable. The layout is plain. |
| [zig](https://ziglang.org) | JS | content | Readable | The introduction and first feature heading are readable. The header has a large blank strip above the menu. |
| [go](https://go.dev) | External | content | Readable | The main text, illustration and two calls to action appear. A skip link overlaps the logo. |
| [sqlite](https://sqlite.org) | JS | content | Readable | Branding and links are clear. A tall menu pushes the body below the fold. |
| [npm](https://www.npmjs.com) | — | challenge | Unavailable | The site returned a browser verification page with HTTP 403. |
| [jquery](https://jquery.com) | JS · External | content | Readable | The site header, navigation and download button are readable. |
| [news](https://www.bbc.com/news) | JS | partial | Layout issue | The BBC banner and a three-column news row appear. There is a large gap above them, the lead headline wraps tightly and the images are missing. |
| [france](https://www.service-public.fr) | JS · External · Blocked 1 | content | Readable | The heading is readable and the top of a banner appears. The image is blurry and the menu clips at the right. One tracking request was blocked. |
| [cern](https://home.cern) | JS | content | Layout issue | The site menu appears. The introductory text is almost invisible on a dark background. |
| [nasa](https://www.nasa.gov) | JS | content | Readable | The site logo, headline and introductory text appear against black. Faint text and a very narrow label cross part of the content. |
| [archive](https://archive.org) | JS | summary | Little content | Only Lumen’s summary appeared with the site title and a link. |
| [openlibrary](https://openlibrary.org) | JS | content | Readable | The logo, account and catalogue navigation, welcome cards and category row appear. A card at the right edge is cut off. |
| [weather](https://www.weather.gov) | JS · External | content | Layout issue | Forecast links and a notice appear. The map overlaps a row of links, and the navigation extends off the right. |
| [youtube](https://www.youtube.com) | — | text | Text | A title and description appear in text view. No videos render. |
| [instagram](https://www.instagram.com) | JS · External | content | Readable | A scrollable consent dialog and the underlying sign-in area appear. Password entry is disabled. Neither choice was used. |
| [reddit](https://www.reddit.com) | JS | images | Little content | Only a speech bubble appears against an empty white page. |
| [steam](https://store.steampowered.com) | JS · External | partial | Layout issue | The site supplies navigation and links, with duplicate menus and little styling. |
| [itch](https://itch.io) | JS · External | partial | Readable | The logo fits alongside the main navigation. Categories, account links and a game description appear, with a blank preview tile. |
| [github docs](https://docs.github.com) | External | content | Readable | The title, navigation and help prompt are readable. Duplicate skip links remain visible. |
| [bootstrap](https://getbootstrap.com/docs/5.3/examples/album/) | JS | content | Readable | A centered heading, description and two styled actions appear under the dark header. |
| [bootstrap forms](https://getbootstrap.com/docs/5.3/forms/overview/) | JS | content | Readable | The introduction, margin and contents list are readable. Password entry stays disabled. |
| [tailwind](https://tailwindcss.com) | JS | partial | Readable | The headline, overview and action links are legible. The browser reports that some of the page is missing. |
| [vue guide](https://vuejs.org/guide/introduction.html) | JS | content | Readable | The introduction and version notice are legible, although the title in the browser footer changes to 404 after scripts run. |
| [mdn fr](https://developer.mozilla.org/fr/docs/Web/CSS) | External | partial | Readable | The article heading, language notice and left column use separate space. Some inline links still break onto new lines. |
| [w3c accessibility](https://www.w3.org/WAI/) | JS | content | Readable | The blue site navigation, accessibility links and introductory sections are legible. |
| [webassembly](https://webassembly.org) | JS | content | Readable | The logo, tabs, definition and links appear. |
| [kotlin](https://kotlinlang.org) | JS | content | Readable | The heading, subtitle and platform links now have readable contrast. The action panels are very dark. |
| [typescript](https://www.typescriptlang.org) | JS | partial | Readable | The main heading, navigation, button and code panel appear side by side. The page is partial. |
| [swift](https://www.swift.org) | JS | partial | Readable | The logo and centered headline appear against a blue background. There is a large gap above the text and the page is partial. |
| [node](https://nodejs.org/en) | JS | content | Readable | The heading and code sample appear in separate columns, with extra space above the heading. |
| [git](https://git-scm.com) | JS | content | Readable | The opening paragraphs, links and branch illustration are legible. The wordmark has low contrast. |
| [llvm](https://llvm.org) | — | tls | Unavailable | The TLS 1.2 handshake lacks the required extended master secret. The browser refuses the connection. |
| [gentoo](https://www.gentoo.org) | JS · External | content | Readable | The header links, welcome text, two actions and a news item are readable over the site’s artwork. The logo falls back to text. |
| [arch](https://archlinux.org) | JS | content | Layout issue | The introduction displays in a narrow left column. The stacked upper menu is clipped and content overlaps below. |
| [ubuntu](https://ubuntu.com) | External | content | Readable | The navigation, two-line heading, introduction, orange download action and media bar appear. |
| [gnome](https://www.gnome.org) | JS · External | content | Readable | The main laptop artwork and headline appear. Several menu labels still overlap at the upper left. |
| [kde](https://kde.org) | JS · External | content | Readable | The donation banner appears above a large wizard illustration that fills most of the opening view. |
| [blender](https://www.blender.org) | — | challenge | Unavailable | The server returned a verification request with HTTP 403. |
| [videolan](https://www.videolan.org) | JS · External | content | Layout issue | The site navigation fills the screen as a mostly unstyled nested list. |
| [godot](https://godotengine.org) | JS | content | Readable | The heading, introduction and download button render against blue. The logo, Donate link and menu appear in a small header. |
| [libreoffice](https://www.libreoffice.org) | — | other | Unavailable | The connection closed before the response finished. |
| [xiph](https://xiph.org) | JS | content | Readable | Branding, side navigation and an opening paragraph appear. The row above the logo runs beyond the window. |
| [mozilla support](https://support.mozilla.org) | — | text | Unavailable | A client challenge appears in text view. The requested support articles are absent. |
| [eff](https://www.eff.org) | JS | content | Readable | The heading, main links and a colorful lynx illustration are clear. |
| [fsf](https://www.fsf.org) | — | tls | Unavailable | The site rejected the TLS connection. |
| [mit cs](https://www.csail.mit.edu) | JS | content | Little content | Only the site identity is visible above a large black area. |
| [stanford](https://www.stanford.edu) | External | partial | Little content | The site navigation and title appear above a large blank area. |
| [oxford](https://www.ox.ac.uk) | JS | partial | Layout issue | The site responded. The main view is dominated by the supplementary navigation and search links, with much of the styling missing. |
| [europe](https://european-union.europa.eu/index_en) | JS | content | Little content | The flag, language and menu labels and site title are followed by empty space. |
| [wikipedia ja](https://ja.wikipedia.org/wiki/HTML) | JS · External | partial | Readable | The Japanese heading, language selector, introduction and information table are visible. Some content is missing. |
| [wikipedia es](https://es.wikipedia.org/wiki/CSS) | JS · External | partial | Readable | The Spanish heading, links and information table are visible. The page is partial. |
| [wikimedia](https://www.wikimedia.org) | JS | content | Readable | A welcome message and illustration are legible, with an empty area above. |
| [arxiv](https://arxiv.org) | JS · External | content | Readable | The introduction, archive selector and search options appear. Branding and some styles are missing. |
| [openstreetmap](https://www.openstreetmap.org) | JS · External | content | Little content | The navigation and account controls appeared above an empty map area. |
| [github learning](https://skills.github.com) | JS | content | Little content | Only a link to the new destination appeared. |
| [mozilla developer](https://developer.mozilla.org/en-US/docs/Web/HTML) | External | content | Readable | The contents, title and introduction use the available width. Breadcrumb labels run together. |
| [mdn color](https://mdn.github.io/dom-examples/auxclick/) | JS · Input | content | Readable | Activating the page changed the background to orange. The centered button label remains legible. |
| [mdn dialog](https://mdn.github.io/dom-examples/htmldialogelement-basic/) | JS · Input | content | Readable | The button opened a centered modal with a dropdown and two actions above a dim background. |
| [mdn popover](https://mdn.github.io/dom-examples/popover-api/basic-declarative/) | JS · Input | content | Readable | Activation displayed a small centered popover above its controls. |
| [mdn blur](https://mdn.github.io/dom-examples/popover-api/blur-background/) | JS · Input | content | Readable | A box with its own heading and paragraph opened. The surrounding blur was absent. |
| [mdn auto](https://mdn.github.io/dom-examples/popover-api/multiple-auto/) | JS · Input | content | Readable | The first popover opened just below its button and the second button stayed beside it. |
| [mdn manual](https://mdn.github.io/dom-examples/popover-api/multiple-manual/) | JS · Input | content | Layout issue | The controls are now arranged in pairs. The first open popover covers the left button in the second row. |
| [mdn nested](https://mdn.github.io/dom-examples/popover-api/nested-popovers/) | JS · Input | content | Readable | A menu appeared below the button with several options and a submenu label. |
| [mdn hint](https://mdn.github.io/dom-examples/popover-api/popover-hint/) | JS · Input | content | Readable | The options appeared above Menu A and the tooltip below it. The options covered some instructions while the menu was open. |
| [mdn toast](https://mdn.github.io/dom-examples/popover-api/toast-popovers/) | JS · Input | content | Readable | The counter changed to one success and a green notification appeared. |
| [mdn greeting](https://mdn.github.io/learning-area/javascript/apis/client-side-storage/web-storage/personal-greeting.html) | JS · Input | content | Readable | The name entered in the field appeared in the heading and greeting. |
| [mdn dom](https://mdn.github.io/learning-area/javascript/apis/document-manipulation/dom-example-manipulated.html) | JS | content | Readable | The image and dynamically inserted message appeared. |
| [mdn prevent](https://mdn.github.io/learning-area/javascript/building-blocks/preventdefault/) | JS · Input | content | Readable | Submitting empty fields produced the validation message without leaving the page. |
| [mdn fetch](https://mdn.github.io/dom-examples/fetch/basic-fetch/) | JS | content | Readable | A script fetched the photograph and displayed purple and white flowers. |
| [mdn media](https://mdn.github.io/dom-examples/mediaquerylist/) | JS | content | Readable | The script reported a wide screen. The text is difficult to read on blue. |
| [mdn resize](https://mdn.github.io/dom-examples/resize-event/) | JS · Input | content | Readable | Maximizing the browser triggered the page callback, which reported a width of 1178 and a height of 569 pixels. |
| [mdn switch](https://mdn.github.io/learning-area/html/forms/toggle-switch-example/) | JS · Input | content | Readable | The toggle became orange and the state label changed to On. |
| [mdn spending](https://mdn.github.io/learning-area/html/tables/advanced/spending-record-finished.html) | JS | content | Readable | The table shows its caption, five columns, four purchases and total. |
| [mdn planets](https://mdn.github.io/learning-area/html/tables/planets-data/) | JS | content | Readable | The grouped table displays its column and row headers. The rightmost columns need horizontal scrolling. |
| [npr](https://text.npr.org) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [guardian](https://www.theguardian.com/international) | JS · External | partial | Layout issue | Headlines appear below a large blank strip. The partial page remained open. |
| [lemonde](https://www.lemonde.fr) | JS · External | partial | Readable | The masthead, navigation tabs, full lead headline and article summary are readable. The right edge of the menu is cropped. |
| [franceinfo](https://www.franceinfo.fr) | JS · External | partial | Layout issue | News links and a lead headline appear. Missing photos leave a large gap and a floating menu covers the text below the headline. |
| [laliga](https://www.laliga.com/en-GB) | JS | partial | Readable | Navigation, competition controls and a match panel appear. The document is partial. |
| [docker](https://docs.docker.com) | — | mime | Unavailable | The browser rejected an unsupported media type or encoding. |
| [android](https://developer.android.com) | External | content | Readable | The site header, navigation and product headline appear on the right. The left side of the hero area is empty. |
| [stackoverflow blog](https://stackoverflow.blog) | JS | partial | Readable | The search and category links are readable with icons. The main list is below the fold. |
| [mozilla blog](https://blog.mozilla.org) | JS | partial | Readable | A featured article fills the opening view. The heading, summary and action are visible in a dark block below the navigation. |
| [mastodon](https://joinmastodon.org) | JS | content | Readable | The illustration, navigation, centered headline and introductory text appear against the night sky. |
| [apple](https://www.apple.com) | JS · External | partial | Readable | The iPhone headline, Learn more and Shop links and the top of a product photo appear. The photo is noticeably soft. |
| [ikea](https://www.ikea.com/fr/fr/) | JS · External | partial | Readable | The search area, category links and first promotion are visible. Some lower labels are crowded. |
| [wikivoyage](https://en.wikivoyage.org/wiki/Paris) | JS · External | partial | Readable | Branding, article links and the opening paragraphs on Paris are readable. A dark strip overlaps part of the title. |
| [svelte guide](https://svelte.dev/docs/svelte/overview) | JS | content | Readable | The overview and sidebar display in separate columns, with a bright strip through the contents control. |
| [mdn observe](https://mdn.github.io/dom-examples/resize-observer/resize-observer-text.html) | JS · Input | content | Readable | The observer control toggled off. Its labels, test paragraph and width field remained readable. |
| [mdn insert](https://mdn.github.io/dom-examples/insert-adjacent/insertAdjacentText.html) | JS · Input | content | Readable | The entered text appeared at the beginning of the blue line. |
| [mdn json](https://mdn.github.io/dom-examples/fetch/fetch-json/) | JS | content | Readable | The script fetched data and displayed product names, details and prices. |
| [mdn text](https://mdn.github.io/dom-examples/fetch/fetch-text/) | JS · Input | content | Readable | Activating the first link fetched and displayed the first chapter below the three links. |
| [mdn storage](https://mdn.github.io/dom-examples/web-storage/) | JS | content | Readable | The color and font controls, image selector and illustration appear. Storage stays inside the document. |
| [mdn verses](https://mdn.github.io/learning-area/javascript/apis/fetching-data/fetch-finish.html) | JS · Input | content | Readable | Selecting Verse 2 fetched and displayed a different stanza. |
| [mdn radius](https://mdn.github.io/dom-examples/resize-observer/resize-observer-border-radius.html) | JS | shapes | Readable | The CSS example drew a centered green rectangle with rounded corners. |
| [mdn products](https://mdn.github.io/learning-area/javascript/apis/fetching-data/can-store/) | JS · Input | content | Readable | Choosing Vegetables and activating Filter results changed the product list. Photos and prices appear without a fresh image request. |
| [wikipedia de](https://de.wikipedia.org/wiki/Berlin) | JS · External | partial | Readable | The Berlin heading, tabs, links and first table rows appeared. The page is partial. |
| [europarl](https://www.europarl.europa.eu/portal/fr) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [meteo](https://meteofrance.com) | JS | content | Layout issue | Social links, a search control and warning links fill the top. The forecast and expected images are absent here. |
| [rfc](https://www.rfc-editor.org) | JS · External | content | Readable | The dark homepage shows search, navigation links and recent documents in two columns. |
| [html spec](https://html.spec.whatwg.org/multipage/) | JS · External | partial | Readable | The standard heading and edition links are legible, with a few references running together. The long page is incomplete. |
| [debian fr](https://www.debian.org/index.fr.html) | JS | partial | Layout issue | The logo and search field appear. A large empty banner and vertical menu push the main text below the window. |
| [npm docs](https://docs.npmjs.com) | JS | content | Readable | The logo, documentation heading and section links render, with two blank header buttons. |
| [gnu bash](https://www.gnu.org/software/bash/) | JS | content | Layout issue | The page opened, but the donation banner and stacked navigation occupied the entire first screen. |
| [gog](https://www.gog.com) | JS · External | summary | Little content | Only a short French summary appears. The storefront is missing. |
| [fortnite](https://www.fortnite.com) | — | challenge | Unavailable | The public website returned a browser verification page with HTTP 403. No game client ran. |
| [valorant](https://playvalorant.com) | JS · Static retry | content | Readable | The public homepage showed its French introduction, play link and news heading after a static retry. Background media is absent. No game client ran. |
| [twitch](https://www.twitch.tv) | JS · External | images | Little content | Only a logo and a dark header appeared. The browser has no video playback. |
| [nvidia](https://www.nvidia.com) | JS · External | partial | Little content | A header and the NVIDIA logo rendered above blank space. |
| [amd](https://www.amd.com) | JS · External | partial | Layout issue | The logo appears, but the introduction is almost white on white. Gray blocks replace pictures. |
| [intel](https://www.intel.com) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [microsoft](https://www.microsoft.com) | JS · External | content | Unavailable | The site displayed an automated-user-agent block with overlapping navigation. It did not supply the homepage. |
| [lequipe](https://www.lequipe.fr) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [france tv](https://www.france.tv) | JS | partial | Layout issue | The page remained open. A menu, two labels and a programme title appear on a large blank dark area. |
| [sncf](https://www.sncf-connect.com) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [fnac](https://www.fnac.com) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [webkit](https://webkit.org) | JS | partial | Readable | Blue background, headline, introduction and links are clear. The browser marks this document as partial. |
| [solid](https://www.solidjs.com) | JS · External | content | Layout issue | The introductory paragraph and link are readable on a blue gradient. A large blank area remains, and the brand name is split from the logo. |
| [mdn svg](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/color) | External | content | Readable | The article heading, compatibility label and two navigation columns are readable. Some breadcrumb text runs together. |
| [mdn cascade](https://developer.mozilla.org/en-US/docs/Web/CSS/Guides/Cascade/Introduction) | External | partial | Readable | The article heading, contents column and introduction display. Some breadcrumb text runs together and the page is partial. |
| [firefox](https://www.firefox.com) | JS · External · Blocked 1 | content | Readable | The navigation, download button, map and language selector heading are visible. One tracking request was blocked. |
| [vivaldi](https://vivaldi.com) | JS | content | Readable | The headline, description, download button and press logos are visible against a dark background. |
| [brave](https://brave.com) | JS · External · Blocked 1 | partial | Layout issue | Columns of marketing text overlap a large graphic. Several labels are cut off. The tracker counter shows a blocked request. |
| [opera](https://www.opera.com) | JS · External | content | Readable | The heading, introductory text and download link appear. The header has little visible navigation. |
| [chromium](https://www.chromium.org) | — | empty | Little content | The browser drew an empty white document with no project information. |
| [winehq](https://www.winehq.org) | — | challenge | Unavailable | The server required browser verification and returned HTTP 403. |
| [reactos](https://reactos.org) | JS · External | content | Layout issue | The logo appears as text and a large blue area pushes most content below the navigation. |
| [7zip](https://www.7-zip.org) | JS | content | Readable | The download tables, navigation, logo and release information appear in separate columns. No downloads were attempted. |
| [obs](https://obsproject.com) | JS · External | content | Readable | The title, navigation, release number and action appear on blue. Some header icons are missing. |
| [ffmpeg](https://ffmpeg.org) | JS | partial | Readable | The site name and introductory text appear with a large dark gap. The browser reports that some content is missing. |
| [gimp](https://www.gimp.org) | JS · External | content | Layout issue | The logo covers part of the introductory heading. The navigation and two action buttons are legible. |
| [inkscape](https://inkscape.org) | JS · External | content | Layout issue | The logo and navigation appear above a large blank black area. A header overlaps the navigation bar. |
| [cnil](https://www.cnil.fr) | External | content | Layout issue | The menu repeats itself, multiple labels run together and the first view contains little beyond navigation. |
| [ratp](https://www.ratp.fr) | — | challenge | Unavailable | The server returned a browser verification page with HTTP 403. |
| [louvre](https://www.louvre.fr) | External | content | Little content | The ticket and language controls and site navigation appear. The main panel underneath is blank. |
| [radio france](https://www.radiofrance.fr) | JS | partial | Layout issue | The programme heading appears. The text below it has very poor contrast and controls and artwork are missing or cut off. |
| [alpine](https://alpinelinux.org) | JS | content | Readable | The project logo, centered headline and description are legible against a blue background. |
| [linux mint](https://linuxmint.com) | JS | content | Readable | The logo, release heading, description and two actions are clear on green. |
| [xfce](https://xfce.org) | JS | content | Layout issue | The heading and a long list of links appear without the expected layout or artwork. |
| [debian handbook](https://debian-handbook.info/) | JS | content | Readable | The handbook title and two reading options appear above a large area of white space. |
| [krita](https://krita.org/en/) | JS | content | Layout issue | A description and download button are readable in a narrow corner. The artwork and logo are missing. |
| [audacity](https://www.audacityteam.org) | JS | content | Readable | The navigation, heading and cookie prompt appear. The logo has poor contrast. No preference was submitted. |
| [notepadpp](https://notepad-plus-plus.org) | JS | content | Readable | The logo and menu have a separate left column. The application description is readable. |
| [thunderbird](https://www.thunderbird.net/en-US/) | JS · Blocked 1 | partial | Readable | The heading, introduction, platform icons and download button appear. A blue square sits in front of the heading and one request was blocked. |
| [nextcloud](https://nextcloud.com) | JS · External | partial | Readable | A launch notice repeats near the menu. The main heading and introduction are legible against blue. The page is partial. |
| [osm wiki](https://wiki.openstreetmap.org/wiki/Main_Page) | JS | content | Readable | The project links, language selector and opening paragraphs are readable. Some languages wrap awkwardly. |
| [openoffice](https://www.openoffice.org) | JS | content | Layout issue | The logo, release announcement and navigation collide. The help links are still readable. |
| [inria](https://www.inria.fr/fr) | JS | content | Little content | Only a narrow strip of navigation and the institution name appear above a large blank area. |
| [institut pasteur](https://www.pasteur.fr/fr) | JS | content | Layout issue | The heading, part of a photograph and donation panel appear. The logo has poor contrast and half the picture area is empty. |
| [sorbonne](https://www.sorbonne-universite.fr) | JS | content | Little content | The site connected and drew the logo and faculty menu. Most of the opening area is blank. |
| [paris](https://www.paris.fr) | JS | content | Readable | The city logo, site navigation and column of quick links appear clearly. |
| [culture](https://www.culture.gouv.fr) | JS · Static retry · External | content | Readable | The story title, summary and date are legible after a static retry. Labels in the top navigation are cut off. |
| [mdn defined](https://mdn.github.io/web-components-examples/defined-pseudo-class/) | JS · Input | content | Readable | Activating the button defined the custom element. The card gained a dark border and a cream background and the button disappeared. |
| [mdn simple template](https://mdn.github.io/web-components-examples/simple-template/) | JS | content | Readable | Two gray panels display custom text, including a list inside the second template. |
| [mdn slotchange](https://mdn.github.io/web-components-examples/slotchange/) | JS · Input | content | Readable | Clicking Pears highlighted it and displayed only its description below the list. |
| [mdn element details](https://mdn.github.io/web-components-examples/element-details/) | JS · Input | content | Readable | Enter expanded the first component and exposed its Attributes section. The second stayed closed. |
| [mdn custom list](https://mdn.github.io/web-components-examples/editable-list/) | JS · Input | content | Readable | Five items and an add field appeared. Activating the first removal control left four rows with no stray outline. |
| [mdn lifecycle](https://mdn.github.io/web-components-examples/life-cycle-callbacks/) | JS · Input | content | Readable | The three buttons appeared. Activating the first button inserted a red square. |
| [mdn composed](https://mdn.github.io/web-components-examples/composed-composed-path/) | JS | content | Readable | Both example messages appeared, including the one inside a closed shadow root. |
| [mdn edit word](https://mdn.github.io/web-components-examples/edit-word/) | JS | content | Readable | The card, details and highlighted words appeared. The first and last names run together. |
| [mdn picture](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/picture) | External | content | Readable | The contents and description of the picture element appear in separate columns. The breadcrumb labels run together. |
| [mdn domparser](https://developer.mozilla.org/en-US/docs/Web/API/DOMParser) | External | content | Readable | The heading, availability label and article introduction appear beside the navigation links. |
| [mdn registry](https://developer.mozilla.org/en-US/docs/Web/API/CustomElementRegistry/define) | External | content | Readable | The method name, support label and introduction appear. Several links in the breadcrumb line touch. |
| [css grid spec](https://www.w3.org/TR/css-grid-1/) | JS | partial | Layout issue | A vertical standards banner obscures the left edge of the title and edition links. The browser marks the page as partial. |
| [curl](https://curl.se) | — | text | Text | The title, introduction and links appear in text view. |
| [cnrs](https://www.cnrs.fr/fr) | JS · External | content | Layout issue | A centered logo and a news section heading appear. Menu text is clipped at the left of the otherwise empty view. |
| [data fr](https://www.data.gouv.fr/) | — | content | Layout issue | The logo, search box and links appear in a narrow vertical stack with little styling. |
| [unesco](https://www.unesco.org/fr) | External | content | Little content | Only the home link and a blue circle appear in an otherwise empty white area. |
