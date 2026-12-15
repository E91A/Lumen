# Signed-out browser survey

The run started on 2026-12-15 at 10:10 UTC. A single 128 MiB QEMU machine used WHPX, an emulated e1000 adapter and the [Lumen browser](browser.md). The instrumented image was built from [3b58468](https://github.com/E91A/Lumen/commit/3b58468c73cef5d51edb4e0470d7043e270b9838). It had SHA-256 `a937c6a1714fcd7ed6a99ee92f8f39651a39efc8dbff76e74256ab7ba5990349`. The VM used temporary live mode. No user disk, browser profile or host JavaScript engine participated.

The tested build showed individual permission buttons in the footer. The [next build](https://github.com/E91A/Lumen/commit/6b86a0821c30eeb60f20e3f632b8e7acc71791ba) grouped them under **Site controls** without changing the defaults. A separate 128 MiB test checked the panel on IANA, Service Public and the signed-out Facebook page.

## Results

A visual review covered 192 opening views and their interaction captures. Entering the address or search started each visit. The browser allowed scripts on 144 pages and external resources on 30 under the site and browser policies. No permission buttons were pressed. No visits required a retry with scripts off. Tracking protection reported 4 blocked requests across 4 visits. These counts exclude resources that were never requested or rejected for other reasons. This is a sample of public pages, including small teaching examples and two keyword searches. It cannot predict how often a random website will work.

| Visual review | Visits | Criterion |
| --- | ---: | --- |
| Readable | 115 | The main content, dialog or intended example could be read or seen. There may be missing elements, incomplete pages or untested controls. |
| Layout issue | 37 | A significant overlap, missing image, contrast issue, broken arrangement or oversized menu interfered with the opening view. |
| Little content | 15 | A shell, error notice, redirect link or nearly empty area took the place of the expected content. |
| Text | 3 | Useful text or search results appeared in text view. |
| Unavailable | 22 | A verification check, network or clock error, server refusal or unsupported response blocked the visit. |
| Stopped | 0 | The page process stopped. |

The browser reported 126 `content`, 37 `partial`, 8 `challenge`, 6 `http`, 4 `text`, 3 `other`, 2 `images`, 2 `tls`, 1 `mime`, 1 `shapes`, 1 `summary`, 1 `empty`. These states measure what reached the drawing surface. A rendered frame can still have unreadable text or only a navigation bar. The survey recorded 0 timeouts and 0 page stops across 192 visits.

On [Facebook](https://www.facebook.com/), the first content frame arrived 5.22 seconds after submitting the address. The settled frame showed the site’s signed-out cookie dialog. Lumen reported 68 script executions, 0 missing scripts, 3 stylesheets and 14 raster draws. Estimated peak page-process memory was 47 MiB. This excludes the rest of the system. Neither consent nor sign-in was attempted. Password entry and account sessions are unsupported.

The review found a visible change on 20 of 20 input checks on MDN examples. The review compared the screenshots before and after each action. A changed control does not validate the rest of the site. No real accounts or private data were used.

## Timing and memory

The 115 readable visits with both measurements had a median of 560 ms to first content and 5.25 MiB of peak page-process memory. These numbers include small examples and exclude all visits outside this subset. They do not measure total VM memory, time to load every asset or time to interaction.

| Action | Visits | Median time to first content | Median peak page memory |
| --- | ---: | ---: | ---: |
| Enter on address | 115 | 560 ms | 5.25 MiB |

The first content measurement ends when the renderer reports text, a field, an image or a shape. Measurements include input delivery, guest scheduling and network latency. Host compilation and other guest checks ran during parts of the survey.

## Reproduction

From a prepared [development checkout](development.md), build an instrumented image and run the [live cases](../tools/web/cases.py). These commands overwrite build outputs, contact the listed public sites and send the two search terms. The test uses the browser’s automatic settings. Only public MDN demonstrations receive interactions after navigation. Run the normal build again to restore release images.

```powershell
python tools/build.py
python tools/build.py --quick --trace-apps
python tools/browser_matrix.py --live --accel whpx
```

Add `--case facebook` or repeat `--case` with other test names to narrow the list. The [survey tool](../tools/browser_matrix.py) writes `out/browser-survey.json`, `out/browser-survey.html` and the captures to `out`. This run produced 232 screenshots. Screenshots stay local. The notes below are from this run only. A new run can differ by region, network timing, server policy, website updates or available resources.

## Visit notes

**JS** and **External** indicate which permissions the browser granted on receipt of the website's response. Each resource still has to pass individual checks. **Blocked** counts requests denied by the tracking filter. **Input** indicates a keyboard or window check after loading. The status column gives the automatic result before visual review.

| Visit | Permissions and checks | Status | Review | Observation |
| --- | --- | --- | --- | --- |
| [facebook](https://www.facebook.com) | JS · External | content | Readable | The French cookie dialog, three-dot menu and two choices appeared automatically. Scrolling was checked separately. No cookie choice or sign-in was submitted. |
| [wikipedia](https://www.wikipedia.org) | JS | content | Readable | The globe, wordmark and language links appeared. Arabic letters still lack connected forms. |
| [wikipedia article](https://en.wikipedia.org/wiki/Rust) | JS · External | content | Readable | The heading, language link, tabs and first paragraph of the Rust article appeared with a contents box. |
| [elitepvpers](https://www.elitepvpers.com) | — | challenge | Unavailable | The domain resolved. The server requested browser verification and returned HTTP 403. |
| Search for “rust language” | — | text | Text | The query “rust language” returned relevant search results with descriptions in text view. |
| [iana](https://www.iana.org) | JS · External | content | Readable | The IANA heading and two information sections are readable. |
| [iana domains](https://www.iana.org/domains/reserved) | JS · External | content | Readable | The page shows its logo, horizontal navigation, heading and reserved domains. |
| [mdn js](https://developer.mozilla.org/en-US/docs/Web/JavaScript) | — | content | Readable | The contents list and article use separate columns. The site header is dark and has low contrast. |
| [mdn list](https://mdn.github.io/learning-area/javascript/apis/document-manipulation/shopping-list-finished.html) | JS · Input | content | Readable | Entering “apples” and activating Add item produced a new row and a Delete button. |
| [mdn guess](https://mdn.github.io/learning-area/javascript/introduction-to-js-1/first-splash/number-guessing-game.html) | JS · Input | content | Readable | The game added 56 to the guess history and showed an error and a hint. |
| [mdn css](https://mdn.github.io/css-examples/flexbox/relationship/flex-layout.html) | JS | content | Readable | Seven boxes wrap into three rows with the final item filling its row. |
| [w3c](https://www.w3.org) | JS | content | Readable | The logo and section links are present. The navigation extends down most of the view. |
| [css](https://www.w3.org/Style/CSS/) | JS | partial | Readable | The header, search box and introduction are distinct. Some letters and separators in the menu still crowd each other. |
| [rust](https://rust-lang.org) | JS | content | Readable | The logo, menu and heading appear. There is too much vertical space between them. |
| [rust book](https://doc.rust-lang.org/book/) | JS | content | Readable | The opening chapter and its links are legible in dark mode. |
| [python](https://www.python.org) | JS | content | Layout issue | The navigation wraps onto two lines and the search controls cover part of the yellow button. |
| [python docs](https://docs.python.org/3/) | JS | content | Readable | Search, version details and documentation links appear with a few stray bullets. |
| [linux](https://www.kernel.org) | — | content | Readable | The logo, site links and the start of the download table are visible. |
| [freebsd](https://www.freebsd.org) | JS · External · Blocked 1 | content | Readable | The banner, logo and release buttons appeared. The footer showed one blocked request. |
| [qemu](https://www.qemu.org) | JS | content | Layout issue | The navigation fills a red panel. Only the end of the headline appears near the bottom, and the main photograph is missing. |
| [mozilla](https://www.mozilla.org) | JS · External | content | Readable | The locale selector heading and site navigation appear with large vertical gaps. |
| [github](https://github.com) | External | partial | Little content | The announcement and navigation bar stayed visible. The large panel below the header was blank. |
| [hacker news](https://news.ycombinator.com) | JS | content | Readable | The numbered article list, orange navigation bar and metadata rows line up. |
| [duckduckgo](https://duckduckgo.com) | JS · External | content | Readable | The homepage kept its logo, search field and links after scripts ran. Keyword searches use the separate Lite endpoint. |
| [google](https://www.google.com) | JS | content | Readable | The wordmark, query field and French buttons appear. Buttons are too wide and footer links crowd together. |
| [stackoverflow](https://stackoverflow.com) | — | challenge | Unavailable | The server requested browser verification with HTTP 403. |
| [react](https://react.dev) | JS | partial | Readable | The title, introduction and buttons remain visible after scripts run. The browser marks the result as partial. |
| [vue](https://vuejs.org) | JS | content | Readable | The headline, navigation and actions are readable. The browser title says 404 even though the homepage is visible. |
| [svelte](https://svelte.dev) | JS | content | Layout issue | The headline is split by a caption. The navigation and call to action appear. |
| [webdev](https://web.dev) | — | content | Layout issue | The expanded navigation and languages occupy most of the opening view. Several styles are missing. |
| [project gutenberg](https://www.gutenberg.org) | JS | content | Readable | Navigation, title and introduction are readable. Search controls overlap slightly. |
| [mit](https://www.mit.edu) | JS | content | Layout issue | The search box appears but the rest of the landing view is mostly blank and some labels have very poor contrast. |
| [wiktionary](https://www.wiktionary.org) | JS | content | Readable | The wordmark, tile graphic and language links appear. Arabic shaping is incomplete. |
| [debian](https://www.debian.org) | JS | content | Layout issue | Search and navigation appear above large empty areas where media should be. |
| [http](https://www.rfc-editor.org/rfc/rfc9110.html) | JS | partial | Readable | The RFC metadata and contents control are visible. The very long specification is cut off. |
| [mdn grid](https://mdn.github.io/css-examples/flexbox/relationship/grid-layout.html) | JS | content | Readable | The example forms three equal columns. The seventh item keeps one column on its own row. |
| Search for “elitepvpers” | — | text | Text | Keyword search returned the forum home page as its first result. Opening the domain requires verification. |
| [wikipedia fr](https://fr.wikipedia.org/wiki/Paris) | JS · External | partial | Readable | The Paris heading, tabs, location, introductory text and part of the city information box appeared. Later content is incomplete. |
| [gnu](https://www.gnu.org) | — | other | Unavailable | The site refused the connection on this visit. |
| [openbsd](https://www.openbsd.org) | JS | content | Readable | The navigation and release information appear in two readable columns. |
| [netsurf](https://www.netsurf-browser.org) | — | content | Readable | The project logo, site navigation and development links are readable. The layout is plain. |
| [zig](https://ziglang.org) | JS | content | Readable | The logo, introduction and first feature heading are readable. The header occupies a lot of space. |
| [go](https://go.dev) | External | content | Readable | The main text, illustration and two calls to action appear. A skip link overlaps the logo. |
| [sqlite](https://sqlite.org) | JS | content | Readable | Branding and links are clear. A tall menu pushes the body below the fold. |
| [npm](https://www.npmjs.com) | — | challenge | Unavailable | The site returned a browser verification page with HTTP 403. |
| [jquery](https://jquery.com) | External | content | Readable | The site header, navigation and download button are readable. |
| [news](https://www.bbc.com/news) | JS | partial | Layout issue | The BBC banner and a three-column news row appear. There is a large gap above them, the lead headline wraps tightly and the images are missing. |
| [france](https://www.service-public.fr) | JS · External · Blocked 1 | content | Readable | The heading, information links and large category tiles appear. The menu clips at the right. One tracking request was blocked. |
| [cern](https://home.cern) | JS | content | Layout issue | The site menu appears. The introductory text is almost invisible on a dark background. |
| [nasa](https://www.nasa.gov) | JS | content | Readable | The logo, headline and introductory paragraph are readable. Some faint alternative text and controls overlap above them. |
| [archive](https://archive.org) | — | content | Little content | The page only requests a JavaScript-capable browser. |
| [openlibrary](https://openlibrary.org) | JS | partial | Layout issue | A tall, mostly empty header pushes the search and catalogue out of view. |
| [weather](https://www.weather.gov) | JS | content | Layout issue | Forecast links and a notice appear. The map overlaps a row of links, and the navigation extends off the right. |
| [youtube](https://www.youtube.com) | — | text | Text | A title and description appear in text view. No videos render. |
| [instagram](https://www.instagram.com) | JS · External | content | Readable | A scrollable consent dialog and the underlying sign-in area appear. Password entry is disabled. Neither choice was used. |
| [reddit](https://www.reddit.com) | JS | images | Little content | Only a speech bubble appears against an empty white page. |
| [steam](https://store.steampowered.com) | JS · External | partial | Layout issue | The site supplies navigation and links, with duplicate menus and little styling. |
| [itch](https://itch.io) | JS | partial | Layout issue | Search inputs and links appear. Top labels and logo text run together. |
| [github docs](https://docs.github.com) | External | content | Readable | The title, navigation and help prompt are readable. Duplicate skip links remain visible. |
| [bootstrap](https://getbootstrap.com/docs/5.3/examples/album/) | JS | content | Readable | A centered heading, description and two styled actions appear under the dark header. |
| [bootstrap forms](https://getbootstrap.com/docs/5.3/forms/overview/) | JS | content | Readable | The introduction, margin and contents list are readable. Password entry stays disabled. |
| [tailwind](https://tailwindcss.com) | JS | partial | Readable | The headline, overview and action links are legible. The browser reports that some of the page is missing. |
| [vue guide](https://vuejs.org/guide/introduction.html) | JS | content | Readable | The introduction and version notice are legible, although the tab title changes to 404 after scripts run. |
| [mdn fr](https://developer.mozilla.org/fr/docs/Web/CSS) | — | partial | Readable | The article heading, language notice and left column use separate space. Some inline links still break onto new lines. |
| [w3c accessibility](https://www.w3.org/WAI/) | JS | content | Readable | The blue site navigation, accessibility links and introductory sections are legible. |
| [webassembly](https://webassembly.org) | JS | content | Readable | The logo, tabs, definition and links appear. |
| [kotlin](https://kotlinlang.org) | JS | content | Readable | The heading, subtitle and platform links now have readable contrast. The action panels are very dark. |
| [typescript](https://www.typescriptlang.org) | JS | partial | Readable | The main heading, navigation, button and code panel appear side by side. The page is partial. |
| [swift](https://www.swift.org) | JS | partial | Readable | The logo and centered headline appear against a blue background. There is a large gap above the text and the page is partial. |
| [node](https://nodejs.org/en) | JS | content | Readable | The heading and code sample appear in separate columns, with extra space above the heading. |
| [git](https://git-scm.com) | JS | content | Readable | The opening paragraphs, links and release panel are legible. The logo has low contrast. |
| [llvm](https://llvm.org) | — | tls | Unavailable | The TLS 1.2 handshake lacks the required extended master secret. The browser refuses the connection. |
| [gentoo](https://www.gentoo.org) | JS | content | Layout issue | The visible navigation is a tall, mostly unstyled list. The logo appears as alternative text. |
| [arch](https://archlinux.org) | — | content | Layout issue | The introduction displays in a narrow left column. The stacked upper menu is clipped and content overlaps below. |
| [ubuntu](https://ubuntu.com) | — | content | Readable | The heading and download action appear with the expected accent color. Some header elements are displaced. |
| [gnome](https://www.gnome.org) | JS | content | Layout issue | The menu overlaps near the top and the main laptop image is absent. |
| [kde](https://kde.org) | JS | content | Readable | A donation banner and introductory text appear with clear typography. |
| [blender](https://www.blender.org) | — | challenge | Unavailable | The server returned a verification request with HTTP 403. |
| [videolan](https://www.videolan.org) | JS | content | Layout issue | The site navigation fills the screen as a mostly unstyled nested list. |
| [godot](https://godotengine.org) | JS | content | Readable | The heading, introduction and download button render against blue. The logo, Donate link and menu appear in a small header. |
| [libreoffice](https://www.libreoffice.org) | External | content | Layout issue | Menu columns collide with the logo and one another. Some labels are unreadable. |
| [xiph](https://xiph.org) | JS | content | Readable | Branding, side navigation and an opening paragraph appear. The row above the logo runs beyond the window. |
| [mozilla support](https://support.mozilla.org) | — | text | Unavailable | A client challenge appears in text view. The requested support articles are absent. |
| [eff](https://www.eff.org) | JS | content | Readable | The headline, navigation and links are clear, with ample white space and a text logo. |
| [fsf](https://www.fsf.org) | — | tls | Unavailable | The site rejected the TLS connection. |
| [mit cs](https://www.csail.mit.edu) | JS | content | Little content | Only the site identity is visible above a large black area. |
| [stanford](https://www.stanford.edu) | External | partial | Little content | The site navigation and title appear above a large blank area. |
| [oxford](https://www.ox.ac.uk) | — | challenge | Unavailable | This visit returned a browser verification page with HTTP 403. |
| [europe](https://european-union.europa.eu/index_en) | JS | content | Little content | The flag, language and menu labels and site title are followed by empty space. |
| [wikipedia ja](https://ja.wikipedia.org/wiki/HTML) | JS · External | partial | Readable | The Japanese heading, language selector, introduction and information table are visible. Some content is missing. |
| [wikipedia es](https://es.wikipedia.org/wiki/CSS) | JS · External | partial | Readable | The Spanish heading, links and information table are visible. The page is partial. |
| [wikimedia](https://www.wikimedia.org) | JS | content | Readable | A welcome message and illustration are legible, with an empty area above. |
| [arxiv](https://arxiv.org) | JS | content | Readable | The introduction, archive selector and search options appear. Branding and some styles are missing. |
| [openstreetmap](https://www.openstreetmap.org) | External | content | Little content | Navigation appeared with a JavaScript warning. No map loaded. |
| [github learning](https://skills.github.com) | JS | content | Little content | Only a link to the new destination appeared. |
| [mozilla developer](https://developer.mozilla.org/en-US/docs/Web/HTML) | — | content | Readable | The contents, title and introduction use the available width. Breadcrumb labels run together. |
| [mdn color](https://mdn.github.io/dom-examples/auxclick/) | JS · Input | content | Readable | Activating the page changed the background to pink. The button label remains legible. |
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
| [guardian](https://www.theguardian.com/international) | JS | partial | Layout issue | Headlines appear below a large blank strip. The partial page remained open. |
| [lemonde](https://www.lemonde.fr) | JS | partial | Readable | The masthead, navigation tabs, full lead headline and article summary are readable. The right edge of the menu is cropped. |
| [franceinfo](https://www.franceinfo.fr) | JS | partial | Layout issue | News links and the lead headline are visible again. Missing photos leave a large gap and the floating menu covers the first paragraph. |
| [laliga](https://www.laliga.com/en-GB) | JS | partial | Readable | Navigation, competition controls and a match panel appear. The document is partial. |
| [docker](https://docs.docker.com) | — | mime | Unavailable | The browser rejected an unsupported media type or encoding. |
| [android](https://developer.android.com) | — | partial | Layout issue | Navigation and language links fill the opening view with little styling. |
| [stackoverflow blog](https://stackoverflow.blog) | JS | partial | Readable | The search and category links are readable with icons. The main list is below the fold. |
| [mozilla blog](https://blog.mozilla.org) | JS | content | Readable | A featured article fills the opening view. The heading, summary and action are visible in a dark block below the navigation. |
| [mastodon](https://joinmastodon.org) | JS | content | Little content | The opening view is white and contains no useful visible content. |
| [apple](https://www.apple.com) | JS · External | partial | Layout issue | The product heading and actions are visible. A long description overlaps the title in place of a product photo. |
| [ikea](https://www.ikea.com/fr/fr/) | JS | partial | Readable | The search area, category links and first promotion are visible. Some lower labels are crowded. |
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
| [rfc](https://www.rfc-editor.org) | JS | content | Readable | The dark homepage shows search, navigation links and recent documents in two columns. |
| [html spec](https://html.spec.whatwg.org/multipage/) | JS | partial | Readable | The standard heading, edition links and contents are legible, with a few links running together. |
| [debian fr](https://www.debian.org/index.fr.html) | JS | content | Layout issue | The logo and search field appear. A large empty banner and vertical menu push the main text below the window. |
| [npm docs](https://docs.npmjs.com) | JS | content | Readable | The logo, documentation heading and section links render, with two blank header buttons. |
| [gnu bash](https://www.gnu.org/software/bash/) | — | other | Unavailable | The connection closed before the page finished loading. |
| [gog](https://www.gog.com) | JS | summary | Little content | Only a short French summary appears. The storefront is missing. |
| [fortnite](https://www.fortnite.com) | — | challenge | Unavailable | The public website returned a browser verification page with HTTP 403. No game client ran. |
| [valorant](https://playvalorant.com) | JS | content | Readable | The public homepage showed its French introduction, play link and news heading. Background media is absent. No game client ran. |
| [twitch](https://www.twitch.tv) | JS | images | Little content | Only a logo and a dark header appeared. The browser has no video playback. |
| [nvidia](https://www.nvidia.com) | JS | partial | Little content | A header and the NVIDIA logo rendered above blank space. |
| [amd](https://www.amd.com) | JS | partial | Layout issue | The logo appears, but the introduction is almost white on white. Gray blocks replace pictures. |
| [intel](https://www.intel.com) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [microsoft](https://www.microsoft.com) | JS | content | Unavailable | The site displayed an automated-user-agent block with overlapping navigation. It did not supply the homepage. |
| [lequipe](https://www.lequipe.fr) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [france tv](https://www.france.tv) | JS | partial | Layout issue | The page remained open. A menu, two labels and a programme title appear on a large blank dark area. |
| [sncf](https://www.sncf-connect.com) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [fnac](https://www.fnac.com) | — | http | Unavailable | The server refused the request with HTTP 403. |
| [webkit](https://webkit.org) | JS | partial | Readable | Blue background, headline, introduction and links are clear. The browser marks this document as partial. |
| [solid](https://www.solidjs.com) | JS · External | content | Layout issue | The introductory paragraph and link are readable on a blue gradient. A large blank area remains, and the brand name is split from the logo. |
| [mdn svg](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/color) | — | content | Readable | The article heading, compatibility label and two navigation columns are readable. Some breadcrumb text runs together. |
| [mdn cascade](https://developer.mozilla.org/en-US/docs/Web/CSS/Guides/Cascade/Introduction) | — | partial | Readable | The article heading, contents column and introduction display. Some breadcrumb text runs together and the page is partial. |
| [firefox](https://www.firefox.com) | External | content | Readable | The navigation, download button, map and language selector heading are visible. |
| [vivaldi](https://vivaldi.com) | JS | content | Readable | The headline, description, download button and press logos are visible against a dark background. |
| [brave](https://brave.com) | JS · External · Blocked 1 | content | Layout issue | Columns of marketing text overlap a large graphic. Several labels are cut off. The tracker counter shows a blocked request. |
| [opera](https://www.opera.com) | JS | content | Readable | The heading, introductory text and download link appear. The header has little visible navigation. |
| [chromium](https://www.chromium.org) | — | empty | Little content | The browser drew an empty white document with no project information. |
| [winehq](https://www.winehq.org) | — | challenge | Unavailable | The server required browser verification and returned HTTP 403. |
| [reactos](https://reactos.org) | JS | content | Layout issue | The logo appears as text and a large blue area pushes most content below the navigation. |
| [7zip](https://www.7-zip.org) | JS | content | Readable | The download tables, navigation, logo and release information appear in separate columns. No downloads were attempted. |
| [obs](https://obsproject.com) | JS · External | content | Readable | The title, navigation, release number and action appear on blue. Some header icons are missing. |
| [ffmpeg](https://ffmpeg.org) | JS | partial | Readable | The site name and introductory text appear above a large dark area. The browser reports that some content is missing. |
| [gimp](https://www.gimp.org) | External | content | Layout issue | The logo covers part of the introductory heading. The navigation and two action buttons are legible. |
| [inkscape](https://inkscape.org) | JS | content | Layout issue | The site heading and release links appear above a large list of languages with little styling. |
| [cnil](https://www.cnil.fr) | — | content | Layout issue | The menu repeats itself, multiple labels run together and the first view contains little beyond navigation. |
| [ratp](https://www.ratp.fr) | — | challenge | Unavailable | The server returned a browser verification page with HTTP 403. |
| [louvre](https://www.louvre.fr) | External | content | Little content | The ticket and language controls and site navigation appear. The main panel underneath is blank. |
| [radio france](https://www.radiofrance.fr) | JS | partial | Layout issue | The opening view stayed open. The programme heading and a line of text are visible, but controls and artwork are missing or cut off. |
| [alpine](https://alpinelinux.org) | JS | content | Readable | The project logo, centered headline and description are legible against a blue background. |
| [linux mint](https://linuxmint.com) | JS | content | Readable | The logo, release heading, description and two actions are clear on green. |
| [xfce](https://xfce.org) | JS | content | Layout issue | The heading and a long list of links appear without the expected layout or artwork. |
| [debian handbook](https://debian-handbook.info/) | JS | content | Readable | The handbook title and two reading options appear above a large area of white space. |
| [krita](https://krita.org/en/) | JS | content | Layout issue | A description and download button are readable in a narrow corner. The artwork and logo are missing. |
| [audacity](https://www.audacityteam.org) | JS | content | Readable | The navigation, heading and download actions are readable. The logo has poor contrast. |
| [notepadpp](https://notepad-plus-plus.org) | JS | content | Readable | The logo and menu have a separate left column. The application description is readable. |
| [thunderbird](https://www.thunderbird.net/en-US/) | JS · Blocked 1 | partial | Readable | The heading, introduction, platform icons and download button appear. A blue square sits in front of the heading and one request was blocked. |
| [nextcloud](https://nextcloud.com) | JS · External | partial | Readable | A launch notice repeats near the menu. The main heading and introduction are legible against blue. The page is partial. |
| [osm wiki](https://wiki.openstreetmap.org/wiki/Main_Page) | JS | content | Readable | The project links, language selector and opening paragraphs are readable. Some languages wrap awkwardly. |
| [openoffice](https://www.openoffice.org) | JS | content | Layout issue | The logo, release announcement and navigation collide. The help links are still readable. |
| [inria](https://www.inria.fr/fr) | JS | content | Little content | Only a narrow strip of navigation and the institution name appear above a large blank area. |
| [institut pasteur](https://www.pasteur.fr/fr) | JS | content | Layout issue | A heading and donation panel appear. The logo and supporting text have very poor contrast, and much of the main area stays empty. |
| [sorbonne](https://www.sorbonne-universite.fr) | — | other | Unavailable | The browser could not read the hardware clock and stopped before the secure connection. |
| [paris](https://www.paris.fr) | JS | content | Readable | The city logo, site navigation and column of quick links appear clearly. |
| [culture](https://www.culture.gouv.fr) | JS | partial | Readable | The featured story, summary and date are legible. The labels in the top navigation are cut off and the page is partial. |
