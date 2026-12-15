# Signed-out browser survey

The run started on 2026-12-15 at 07:58 UTC. A single 128 MiB QEMU machine used WHPX, an emulated e1000 adapter and the [Lumen browser](browser.md). The instrumented image was built from [61cfe8b](https://github.com/E91A/Lumen/commit/61cfe8b35fc5b31b1bc3785e7473626740f3b303). It had SHA-256 `9aa3f06ddbda6bc6858dec3cf2b0a65d5b154d30803386b52f0cc9fc32b30d6c`. The VM used temporary live mode. No user disk, browser profile or host JavaScript engine participated.

## Results

A visual review covered 176 opening views and their interaction captures. Each visit started with scripts and external files disabled. The survey separately enabled scripts on 33 visits and external files on 6. The final column describes the last tested state. This is a sample of public pages, including small teaching examples and two keyword searches. It cannot predict how often a random website will work.

| Visual review | Visits | Criterion |
| --- | ---: | --- |
| Readable | 107 | The main content, dialog or intended example could be read or seen. There may be missing elements, incomplete pages or untested controls. |
| Layout issue | 34 | A significant overlap, missing image, contrast issue, broken arrangement or oversized menu interfered with the opening view. |
| Little content | 14 | A shell, error notice, redirect link or nearly empty area took the place of the expected content. |
| Text | 4 | Useful text or search results appeared in text view. |
| Unavailable | 16 | Verification, server refusal, a redirect limit, a TLS problem or an unsupported response blocked the visit. |
| Stopped | 1 | The page process stopped. |

The browser reported 118 `content`, 33 `partial`, 6 `http`, 5 `text`, 4 `challenge`, 2 `images`, 2 `tls`, 1 `mime`, 1 `shapes`, 1 `summary`, 1 `redirect`, 1 `empty`, 1 `stopped`. These states measure what reached the drawing surface. A rendered frame can still have unreadable text or only a navigation bar. The survey harness recorded no loading timeouts. Lumen stopped the Radio France page process when it exceeded its time budget. That was the only stop across 215 measured stages.

On [Facebook](https://www.facebook.com/), the first response showed a summary. Enabling scripts alone left 12 scripts missing. After **Load external**, the first content frame arrived in 5.34 seconds, measured from that permission change. The settled frame showed the site’s signed-out cookie dialog. Lumen reported 68 script executions, 0 missing scripts, 3 stylesheets and 14 raster draws. Estimated peak page-process memory was 46 MiB. This excludes the rest of the system. Neither consent nor sign-in was attempted. Password entry and account sessions are unsupported.

Of 20 input checks on MDN examples, 20 produced a visible change in the content rectangle. The review compared the screenshots before and after each action. A changed control does not validate the rest of the site. No real accounts or private data were used.

## Timing and memory

The 107 readable visits with both measurements had a median of 847 ms to first content and 4.06 MiB of peak page-process memory. These numbers include small examples and exclude all visits outside this subset. They do not measure total VM memory, time to load every asset or time to interaction.

| Action starting the last stage | Visits | Median time to first content | Median peak page memory |
| --- | ---: | ---: | ---: |
| Enter on address | 76 | 850 ms | 4.50 MiB |
| Run scripts | 27 | 732 ms | 2.00 MiB |
| Load external | 4 | 940 ms | 25.13 MiB |

The first content measurement ends when the renderer reports text, a field, an image or a shape. A permission change restarts the page. These rows cover different groups of sites and their timings start at different actions. Measurements include input delivery, guest scheduling and network latency. Host compilation and other guest checks ran during parts of the survey.

## Reproduction

From a prepared [development checkout](development.md), build an instrumented image and run the [live cases](../tools/web/cases.py). These commands overwrite build outputs, contact the listed public sites and send the two search terms. The survey enables only the permissions specified per visit. Run the normal build again to restore release images.

```powershell
python tools/build.py
python tools/build.py --quick --trace-apps
python tools/browser_matrix.py --live --accel whpx
```

Add `--case facebook` or repeat `--case` with other test names to narrow the list. The [survey tool](../tools/browser_matrix.py) writes `out/browser-survey.json`, `out/browser-survey.html` and the captures to `out`. This run produced 255 screenshots. Screenshots stay local. The notes below are from this run only. A new run can differ by region, network timing, server policy, website updates or available resources.

## Visit notes

**Default** uses the initial permissions. **JS** indicates the scripts step. **External** indicates the additional files step. **Input** indicates a keyboard or window resize check after the load. The status column gives the automatic result before manual review.

| Visit | Steps | Status | Review | Observation |
| --- | --- | --- | --- | --- |
| [facebook](https://www.facebook.com) | JS + External | content | Readable | The French cookie dialog, three-dot menu and two choices appeared. Its body scrolled in a separate check. No consent or sign-in was attempted. |
| [wikipedia](https://www.wikipedia.org) | Default | content | Readable | The globe, wordmark and language links appeared. Arabic letters still lack connected forms. |
| [wikipedia article](https://en.wikipedia.org/wiki/Rust) | Default | content | Readable | The contents, article heading and tabs are visible. Some icons look incomplete. |
| [elitepvpers](https://www.elitepvpers.com) | Default | challenge | Unavailable | The domain resolved. The server requested browser verification and returned HTTP 403. |
| Search for “rust language” | Default | text | Text | The query “rust language” returned relevant search results with descriptions in text view. |
| [iana](https://www.iana.org) | Default | content | Readable | The IANA heading and two information sections are readable. |
| [iana domains](https://www.iana.org/domains/reserved) | Default | content | Readable | The page shows its logo, horizontal navigation, heading and reserved domains. |
| [mdn js](https://developer.mozilla.org/en-US/docs/Web/JavaScript) | Default | content | Readable | The article and contents are in separate columns. Some links break onto their own lines. |
| [mdn list](https://mdn.github.io/learning-area/javascript/apis/document-manipulation/shopping-list-finished.html) | JS · Input | content | Readable | Entering “apples” and activating Add item produced a new row and a Delete button. |
| [mdn guess](https://mdn.github.io/learning-area/javascript/introduction-to-js-1/first-splash/number-guessing-game.html) | JS · Input | content | Readable | The game added 56 to the guess history and showed an error and a hint. |
| [mdn css](https://mdn.github.io/css-examples/flexbox/relationship/flex-layout.html) | Default | content | Readable | Seven boxes wrap into three rows with the final item filling its row. |
| [w3c](https://www.w3.org) | Default | content | Readable | The logo and section links are present. The navigation extends down most of the view. |
| [css](https://www.w3.org/Style/CSS/) | Default | partial | Readable | The header, search box and introduction are distinct. Some letters and separators in the menu still crowd each other. |
| [rust](https://rust-lang.org) | Default | content | Readable | The logo, menu and heading appear. There is too much vertical space between them. |
| [rust book](https://doc.rust-lang.org/book/) | Default | content | Readable | The opening chapter and its links are legible in dark mode. |
| [python](https://www.python.org) | JS | content | Layout issue | The menu now spans two rows. The search panel still covers part of the yellow button. |
| [python docs](https://docs.python.org/3/) | Default | content | Readable | Search, version details and documentation links appear with a few stray bullets. |
| [linux](https://www.kernel.org) | Default | content | Readable | The logo, site links and the start of the download table are visible. |
| [freebsd](https://www.freebsd.org) | External | content | Readable | The banner, logo and release buttons appear after external styles load. |
| [qemu](https://www.qemu.org) | Default | content | Layout issue | The navigation fills a red panel. Only the end of the headline appears near the bottom, and the main photograph is missing. |
| [mozilla](https://www.mozilla.org) | Default | content | Readable | The locale selector heading and site navigation appear with large vertical gaps. |
| [github](https://github.com) | External | partial | Little content | The announcement and header icons appear, but the main section below them is blank after external styles load. |
| [hacker news](https://news.ycombinator.com) | Default | content | Readable | The numbered article list, orange navigation bar and metadata rows line up. |
| [duckduckgo](https://duckduckgo.com) | JS | content | Readable | The homepage kept its logo, search field and links after scripts ran. Keyword searches use the separate Lite endpoint. |
| [google](https://www.google.com) | Default | content | Readable | The wordmark, query field and French buttons appear. Buttons are too wide and footer links crowd together. |
| [stackoverflow](https://stackoverflow.com) | Default | challenge | Unavailable | The server requested browser verification with HTTP 403. |
| [react](https://react.dev) | JS | partial | Readable | The title, introduction and buttons remain visible after scripts run. The browser marks the result as partial. |
| [vue](https://vuejs.org) | JS | content | Readable | The headline, navigation and actions are readable. The browser title says 404 even though the homepage is visible. |
| [svelte](https://svelte.dev) | JS | content | Layout issue | A small caption crosses the wrapped headline. The menu and action link are visible. |
| [webdev](https://web.dev) | Default | content | Layout issue | The expanded navigation and languages occupy most of the opening view. Several styles are missing. |
| [project gutenberg](https://www.gutenberg.org) | Default | content | Readable | Navigation, title and introduction are readable. Search controls overlap slightly. |
| [mit](https://www.mit.edu) | Default | content | Layout issue | The search box appears but the rest of the landing view is mostly blank and some labels have very poor contrast. |
| [wiktionary](https://www.wiktionary.org) | Default | content | Readable | The wordmark, tile graphic and language links appear. Arabic shaping is incomplete. |
| [debian](https://www.debian.org) | Default | content | Layout issue | Search and navigation appear above large empty areas where media should be. |
| [http](https://www.rfc-editor.org/rfc/rfc9110.html) | Default | partial | Readable | The RFC metadata and contents control are visible. The very long specification is cut off. |
| [mdn grid](https://mdn.github.io/css-examples/flexbox/relationship/grid-layout.html) | Default | content | Readable | The example forms three equal columns. The seventh item keeps one column on its own row. |
| Search for “elitepvpers” | Default | text | Text | Keyword search returned the forum home page as its first result. Opening the domain requires verification. |
| [wikipedia fr](https://fr.wikipedia.org/wiki/Paris) | Default | partial | Readable | The French heading, article tabs, contents and first line appear. The document is truncated. |
| [gnu](https://www.gnu.org) | Default | content | Readable | The campaign banner, project logo and multicolumn menu are readable. The article starts below the opening view. |
| [openbsd](https://www.openbsd.org) | Default | content | Readable | The navigation and release information appear in two readable columns. |
| [netsurf](https://www.netsurf-browser.org) | Default | content | Readable | The project logo, site navigation and development links are readable. The layout is plain. |
| [zig](https://ziglang.org) | Default | content | Readable | The logo, introduction and first feature heading are readable. The header occupies a lot of space. |
| [go](https://go.dev) | Default | content | Readable | The main text, illustration and two calls to action appear. A skip link overlaps the logo. |
| [sqlite](https://sqlite.org) | Default | content | Readable | Branding and links are clear. A tall menu pushes the body below the fold. |
| [npm](https://www.npmjs.com) | Default | content | Layout issue | The server returned a page this time. The notice and menu appear but a very large logo dominates the opening view. |
| [jquery](https://jquery.com) | Default | content | Readable | The site header, navigation and download button are readable. |
| [news](https://www.bbc.com/news) | Default | partial | Layout issue | The BBC banner and a three-column news row appear. There is a large gap above them, the lead headline wraps tightly and the images are missing. |
| [france](https://www.service-public.fr) | Default | content | Readable | The French heading and first illustration are visible. A script warning remains and the menu clips at the edge. |
| [cern](https://home.cern) | Default | content | Layout issue | The site menu appears. The introductory text is almost invisible on a dark background. |
| [nasa](https://www.nasa.gov) | Default | content | Readable | The logo, headline and introductory paragraph are readable. Some faint alternative text and controls overlap above them. |
| [archive](https://archive.org) | Default | content | Little content | The opening view asks for JavaScript and displays no collection. |
| [openlibrary](https://openlibrary.org) | Default | content | Layout issue | A tall, mostly empty header pushes the search and catalogue out of view. |
| [weather](https://www.weather.gov) | Default | content | Layout issue | Forecast links and a notice appear. The map overlaps a row of links, and the navigation extends off the right. |
| [youtube](https://www.youtube.com) | Default | text | Text | A title and description appear in text view. No videos render. |
| [instagram](https://www.instagram.com) | JS + External | content | Readable | A scrollable consent dialog and the underlying sign-in area appear. Password entry is disabled. Neither choice was used. |
| [reddit](https://www.reddit.com) | Default | images | Little content | A large speech bubble is the only visible page content. |
| [steam](https://store.steampowered.com) | Default | partial | Layout issue | The site supplies navigation and links, with duplicate menus and little styling. |
| [itch](https://itch.io) | Default | partial | Layout issue | Search inputs and links appear. Top labels and logo text run together. |
| [github docs](https://docs.github.com) | External | content | Readable | The title, navigation and help prompt are readable. Duplicate skip links remain visible. |
| [bootstrap](https://getbootstrap.com/docs/5.3/examples/album/) | Default | content | Readable | A centered heading, description and two styled actions appear under the dark header. |
| [bootstrap forms](https://getbootstrap.com/docs/5.3/forms/overview/) | Default | content | Readable | The introduction, margin and contents list are readable. Password entry stays disabled. |
| [tailwind](https://tailwindcss.com) | Default | partial | Readable | The headline, overview and action links are legible. The browser reports that some of the page is missing. |
| [vue guide](https://vuejs.org/guide/introduction.html) | JS | content | Readable | The introduction and version notice are legible, although the tab title changes to 404 after scripts run. |
| [mdn fr](https://developer.mozilla.org/fr/docs/Web/CSS) | Default | partial | Readable | The article heading, language notice and left column use separate space. Some inline links still break onto new lines. |
| [w3c accessibility](https://www.w3.org/WAI/) | Default | content | Readable | The blue site navigation, accessibility links and introductory sections are legible. |
| [webassembly](https://webassembly.org) | Default | content | Readable | The logo, tabs, definition and links appear. |
| [kotlin](https://kotlinlang.org) | Default | content | Readable | The heading, subtitle and platform links now have readable contrast. The action panels are very dark. |
| [typescript](https://www.typescriptlang.org) | Default | partial | Readable | The main heading, navigation, button and code panel appear side by side. The page is partial. |
| [swift](https://www.swift.org) | Default | partial | Readable | The logo and centered headline appear against an orange background. There is a large gap above the text and the page is partial. |
| [node](https://nodejs.org/en) | JS | content | Readable | The heading and code sample appear in separate columns, with extra space above the heading. |
| [git](https://git-scm.com) | Default | content | Readable | The opening paragraphs, links and release panel are legible. The logo has low contrast. |
| [llvm](https://llvm.org) | Default | tls | Unavailable | The TLS 1.2 handshake lacks the required extended master secret. The browser refuses the connection. |
| [gentoo](https://www.gentoo.org) | Default | content | Layout issue | The visible navigation is a tall, mostly unstyled list. The logo appears as alternative text. |
| [arch](https://archlinux.org) | Default | content | Layout issue | The introduction displays in a narrow left column. The stacked upper menu is clipped and content overlaps below. |
| [ubuntu](https://ubuntu.com) | Default | content | Readable | The heading and download action appear with the expected accent color. Some header elements are displaced. |
| [gnome](https://www.gnome.org) | Default | content | Layout issue | The menu overlaps near the top and the main laptop image is absent. |
| [kde](https://kde.org) | Default | content | Readable | A donation banner and introductory text appear with clear typography. |
| [blender](https://www.blender.org) | Default | challenge | Unavailable | The server returned a verification request with HTTP 403. |
| [videolan](https://www.videolan.org) | Default | content | Layout issue | The site navigation fills the screen as a mostly unstyled nested list. |
| [godot](https://godotengine.org) | Default | content | Readable | The heading, introduction and download button render against blue. The logo, Donate link and menu appear in a small header. |
| [libreoffice](https://www.libreoffice.org) | Default | content | Layout issue | Menu columns collide with the logo and one another. Some labels are unreadable. |
| [xiph](https://xiph.org) | Default | content | Readable | Branding, side navigation and an opening paragraph appear. The row above the logo runs beyond the window. |
| [mozilla support](https://support.mozilla.org) | Default | text | Unavailable | A client challenge appears in text view. The requested support articles are absent. |
| [eff](https://www.eff.org) | Default | content | Readable | The headline, navigation and links are clear, with ample white space and a text logo. |
| [fsf](https://www.fsf.org) | Default | tls | Unavailable | The site rejected the TLS connection. |
| [mit cs](https://www.csail.mit.edu) | Default | content | Little content | Only the site identity is visible above a large black area. |
| [stanford](https://www.stanford.edu) | Default | partial | Little content | The site navigation and title appear above a large blank area. |
| [oxford](https://www.ox.ac.uk) | Default | partial | Readable | The crest, search and menu controls and a lead story appear. A description replaces the accompanying photograph and the page is partial. |
| [europe](https://european-union.europa.eu/index_en) | Default | content | Little content | The flag, language and menu labels and site title are followed by empty space. |
| [wikipedia ja](https://ja.wikipedia.org/wiki/HTML) | Default | partial | Readable | The Japanese contents, language controls and article heading are visible. The page is partial. |
| [wikipedia es](https://es.wikipedia.org/wiki/CSS) | Default | partial | Readable | The Spanish links, heading and opening sentence appear. The page is partial. |
| [wikimedia](https://www.wikimedia.org) | Default | content | Readable | A welcome message and illustration are legible, with an empty area above. |
| [arxiv](https://arxiv.org) | Default | content | Readable | The introduction, archive selector and search options appear. Branding and some styles are missing. |
| [openstreetmap](https://www.openstreetmap.org) | Default | content | Little content | The header and a script requirement are visible. There is no map in this mode. |
| [github learning](https://skills.github.com) | Default | content | Little content | Only a link to the new destination appeared. |
| [mozilla developer](https://developer.mozilla.org/en-US/docs/Web/HTML) | Default | content | Readable | The contents, title and introduction use the available width. Breadcrumb labels run together. |
| [mdn color](https://mdn.github.io/dom-examples/auxclick/) | JS · Input | content | Readable | Activation changed the background to purple. The resulting contrast with the black text was low. |
| [mdn dialog](https://mdn.github.io/dom-examples/htmldialogelement-basic/) | JS · Input | content | Readable | The button opened a centered modal with a dropdown and two actions above a dim background. |
| [mdn popover](https://mdn.github.io/dom-examples/popover-api/basic-declarative/) | Default · Input | content | Readable | Activation displayed a small centered popover above its controls. |
| [mdn blur](https://mdn.github.io/dom-examples/popover-api/blur-background/) | Default · Input | content | Readable | A box with its own heading and paragraph opened. The surrounding blur was absent. |
| [mdn auto](https://mdn.github.io/dom-examples/popover-api/multiple-auto/) | Default · Input | content | Readable | The first popover opened just below its button and the second button stayed beside it. |
| [mdn manual](https://mdn.github.io/dom-examples/popover-api/multiple-manual/) | Default · Input | content | Layout issue | The controls are now arranged in pairs. The first open popover covers the left button in the second row. |
| [mdn nested](https://mdn.github.io/dom-examples/popover-api/nested-popovers/) | JS · Input | content | Readable | A menu appeared below the button with several options and a submenu label. |
| [mdn hint](https://mdn.github.io/dom-examples/popover-api/popover-hint/) | JS · Input | content | Readable | The options appeared above Menu A and the tooltip below it. The options covered some instructions while the menu was open. |
| [mdn toast](https://mdn.github.io/dom-examples/popover-api/toast-popovers/) | JS · Input | content | Readable | The counter changed to one success and a green notification appeared. |
| [mdn greeting](https://mdn.github.io/learning-area/javascript/apis/client-side-storage/web-storage/personal-greeting.html) | JS · Input | content | Readable | The name entered in the field appeared in the heading and greeting. |
| [mdn dom](https://mdn.github.io/learning-area/javascript/apis/document-manipulation/dom-example-manipulated.html) | JS | content | Readable | The image and dynamically inserted message appeared. |
| [mdn prevent](https://mdn.github.io/learning-area/javascript/building-blocks/preventdefault/) | JS · Input | content | Readable | Submitting empty fields produced the validation message without leaving the page. |
| [mdn fetch](https://mdn.github.io/dom-examples/fetch/basic-fetch/) | JS | content | Readable | A script fetched the photograph and displayed purple and white flowers. |
| [mdn media](https://mdn.github.io/dom-examples/mediaquerylist/) | JS | content | Readable | The script reported a wide screen. The text is difficult to read on blue. |
| [mdn resize](https://mdn.github.io/dom-examples/resize-event/) | JS · Input | content | Readable | Maximizing the browser triggered the page callback, which reported a width of 1178 and a height of 569 pixels. |
| [mdn switch](https://mdn.github.io/learning-area/html/forms/toggle-switch-example/) | Default · Input | content | Readable | The toggle became orange and the state label changed to On. |
| [mdn spending](https://mdn.github.io/learning-area/html/tables/advanced/spending-record-finished.html) | Default | content | Readable | The table shows its caption, five columns, four purchases and total. |
| [mdn planets](https://mdn.github.io/learning-area/html/tables/planets-data/) | Default | content | Readable | The grouped table displays its column and row headers. The rightmost columns need horizontal scrolling. |
| [npr](https://text.npr.org) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [guardian](https://www.theguardian.com/international) | Default | partial | Layout issue | Headlines appear below a large blank strip. The partial page remained open. |
| [lemonde](https://www.lemonde.fr) | Default | partial | Readable | The masthead, section menu and first story are distinct. One header label is clipped on the right. The browser marks the document as partial. |
| [franceinfo](https://www.franceinfo.fr) | Default | partial | Layout issue | The two navigation rows are distinct and the headline is readable. There is no photograph and the floating menu covers part of the introduction. |
| [laliga](https://www.laliga.com/en-GB) | Default | partial | Readable | Navigation, competition controls and a match panel appear. The document is partial. |
| [docker](https://docs.docker.com) | Default | mime | Unavailable | The browser rejected an unsupported media type or encoding. |
| [android](https://developer.android.com) | Default | partial | Layout issue | Navigation and language links fill the opening view with little styling. |
| [stackoverflow blog](https://stackoverflow.blog) | Default | partial | Readable | The search and category links are readable with icons. The main list is below the fold. |
| [mozilla blog](https://blog.mozilla.org) | Default | content | Readable | The feature article title, introduction and action appear with a high contrast theme. |
| [mastodon](https://joinmastodon.org) | Default | content | Little content | The opening view is white and contains no useful visible content. |
| [apple](https://www.apple.com) | Default | partial | Layout issue | The product heading and actions appear. A long product description appears where the photograph should be. |
| [ikea](https://www.ikea.com/fr/fr/) | Default | partial | Readable | The search area, category links and first promotion are visible. Some lower labels are crowded. |
| [wikivoyage](https://en.wikivoyage.org/wiki/Paris) | Default | partial | Readable | Branding, contents and the Paris page links appear in the partial document. |
| [svelte guide](https://svelte.dev/docs/svelte/overview) | JS | content | Readable | The overview and sidebar display in separate columns, with a bright strip through the contents control. |
| [mdn observe](https://mdn.github.io/dom-examples/resize-observer/resize-observer-text.html) | JS · Input | content | Readable | The observer control toggled off. Its labels, test paragraph and width field remained readable. |
| [mdn insert](https://mdn.github.io/dom-examples/insert-adjacent/insertAdjacentText.html) | JS · Input | content | Readable | The entered text appeared at the beginning of the blue line. |
| [mdn json](https://mdn.github.io/dom-examples/fetch/fetch-json/) | JS | content | Readable | The script fetched data and displayed product names, details and prices. |
| [mdn text](https://mdn.github.io/dom-examples/fetch/fetch-text/) | JS · Input | content | Readable | Activating the first link fetched and displayed the first chapter below the three links. |
| [mdn storage](https://mdn.github.io/dom-examples/web-storage/) | JS | content | Readable | The color and font controls, image selector and illustration appear. Storage stays inside the document. |
| [mdn verses](https://mdn.github.io/learning-area/javascript/apis/fetching-data/fetch-finish.html) | JS · Input | content | Readable | Selecting Verse 2 fetched and displayed a different stanza. |
| [mdn radius](https://mdn.github.io/dom-examples/resize-observer/resize-observer-border-radius.html) | JS | shapes | Readable | The CSS example drew a centered green rectangle with rounded corners. |
| [mdn products](https://mdn.github.io/learning-area/javascript/apis/fetching-data/can-store/) | JS · Input | content | Readable | Choosing Vegetables and activating Filter results changed the product list. Photos and prices appear without a fresh image request. |
| [wikipedia de](https://de.wikipedia.org/wiki/Berlin) | Default | partial | Readable | The contents, location links and Berlin article heading appear on a partial page. |
| [europarl](https://www.europarl.europa.eu/portal/fr) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [meteo](https://meteofrance.com) | Default | content | Layout issue | Social links, a search control and warning links fill the top. The forecast and expected images are absent here. |
| [rfc](https://www.rfc-editor.org) | Default | content | Layout issue | A script warning and long navigation list take over the opening view. |
| [html spec](https://html.spec.whatwg.org/multipage/) | Default | partial | Readable | The standard heading, edition links and contents are legible, with a few links running together. |
| [debian fr](https://www.debian.org/index.fr.html) | Default | content | Layout issue | The logo and search field appear. A large empty banner and vertical menu push the main text below the window. |
| [npm docs](https://docs.npmjs.com) | Default | content | Readable | The logo, documentation heading and section links render, with two blank header buttons. |
| [gnu bash](https://www.gnu.org/software/bash/) | Default | content | Readable | A banner, branding and navigation are legible. The Bash section begins below this view. |
| [gog](https://www.gog.com) | JS | summary | Little content | The storefront remained a short French summary after scripts ran. |
| [fortnite](https://www.fortnite.com) | Default | redirect | Unavailable | The public website exceeded the redirect limit. No game client ran. |
| [valorant](https://playvalorant.com) | Default | content | Readable | The public homepage showed its French introduction, play link and news heading. Background media is absent. No game client ran. |
| [twitch](https://www.twitch.tv) | JS | images | Little content | Only a logo and a dark header appeared. The browser has no video playback. |
| [nvidia](https://www.nvidia.com) | Default | partial | Little content | A header and the NVIDIA logo rendered above blank space. |
| [amd](https://www.amd.com) | Default | partial | Layout issue | The logo appears, but the introduction is almost white on white. Gray blocks replace pictures. |
| [intel](https://www.intel.com) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [microsoft](https://www.microsoft.com) | Default | content | Unavailable | The site displayed an automated-user-agent block with overlapping navigation. It did not supply the homepage. |
| [lequipe](https://www.lequipe.fr) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [france tv](https://www.france.tv) | Default | partial | Layout issue | A programme title and tags are visible, but a large blurred graphic occupies most of the view. Video playback is unavailable. |
| [sncf](https://www.sncf-connect.com) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [fnac](https://www.fnac.com) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [webkit](https://webkit.org) | Default | partial | Readable | Blue background, headline, introduction and links are clear. The browser marks this document as partial. |
| [solid](https://www.solidjs.com) | External | content | Layout issue | The introductory paragraph and link are readable on a blue gradient. A large blank area remains, and the brand name is split from the logo. |
| [mdn svg](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/color) | Default | content | Readable | The article heading, compatibility label and two navigation columns are readable. Some breadcrumb text runs together. |
| [mdn cascade](https://developer.mozilla.org/en-US/docs/Web/CSS/Guides/Cascade/Introduction) | Default | partial | Readable | The article heading, contents column and introduction display. Some breadcrumb text runs together and the page is partial. |
| [firefox](https://www.firefox.com) | Default | content | Readable | The navigation, download button, map and language selector heading are visible. |
| [vivaldi](https://vivaldi.com) | Default | content | Readable | The headline, description, download button and press logos are visible against a dark background. |
| [brave](https://brave.com) | Default | content | Layout issue | Columns of marketing text overlap a large graphic. Several labels are cut off. |
| [opera](https://www.opera.com) | Default | content | Readable | The heading, introductory text and download link appear. The header has little visible navigation. |
| [chromium](https://www.chromium.org) | Default | empty | Little content | The browser drew an empty white document with no project information. |
| [winehq](https://www.winehq.org) | Default | challenge | Unavailable | The server required browser verification and returned HTTP 403. |
| [reactos](https://reactos.org) | Default | content | Layout issue | The navigation is readable, but the logo is missing and most of the headline falls outside the blue panel. |
| [7zip](https://www.7-zip.org) | Default | content | Readable | The download tables, navigation, logo and release information appear in separate columns. No downloads were attempted. |
| [obs](https://obsproject.com) | Default | content | Readable | The project title, navigation and latest release appear. Some social icons are missing. |
| [ffmpeg](https://ffmpeg.org) | Default | partial | Readable | The site name and multiline introduction are readable, with excessive empty space above the text. The page is partial. |
| [gimp](https://www.gimp.org) | Default | content | Layout issue | The logo covers part of the introductory heading. The navigation and two action buttons are legible. |
| [inkscape](https://inkscape.org) | Default | content | Layout issue | The site heading and release links appear above a large list of languages with little styling. |
| [cnil](https://www.cnil.fr) | Default | content | Layout issue | The menu repeats itself, multiple labels run together and the first view contains little beyond navigation. |
| [ratp](https://www.ratp.fr) | Default | text | Text | The text view shows transit updates and links. Some link labels contain a null placeholder. |
| [louvre](https://www.louvre.fr) | Default | content | Little content | The ticket and language controls and site navigation appear. The main panel underneath is blank. |
| [radio france](https://www.radiofrance.fr) | Default | stopped | Stopped | The first part of the page appeared, then the renderer stopped. The browser displayed the text view and a reload button. |
