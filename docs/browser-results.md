# Signed-out browser survey

The run started on 2026-12-15 at 06:46 UTC. A single 128 MiB QEMU machine used WHPX, an emulated e1000 adapter and the [Lumen browser](browser.md). The instrumented image was built from [38406dc](https://github.com/E91A/Lumen/commit/38406dc236f1637dcf6748c6f5e3b24c7c8a0a56). It had SHA-256 `3fe8916677814bfb6c11291b93aace813d74a0e2f2dac546504026fc69478344`. The VM used temporary live mode. No user disk, browser profile or host JavaScript engine participated.

## Results

A visual review covered 160 opening views and their interaction captures. Each visit started with scripts and external files disabled. The survey separately enabled scripts on 33 visits and external files on 6. The final column describes the last tested state. This is a sample of public pages, including small teaching examples and two keyword searches. It cannot predict how often a random website will work.

| Visual review | Visits | Criterion |
| --- | ---: | --- |
| Readable | 97 | The main content, dialog or intended example could be read or seen. There may be missing elements, incomplete pages or untested controls. |
| Layout issue | 31 | A significant overlap, missing image, contrast issue, broken arrangement or oversized menu interfered with the opening view. |
| Little content | 12 | A shell, error notice, redirect link or nearly empty area took the place of the expected content. |
| Text | 3 | Useful text or search results appeared in text view. |
| Unavailable | 17 | A challenge, server refusal, TLS problem or unsupported response blocked the visit. |
| Stopped | 0 | The page process stopped. |

The browser reported 104 `content`, 33 `partial`, 6 `challenge`, 6 `http`, 4 `text`, 2 `images`, 2 `tls`, 1 `mime`, 1 `shapes`, 1 `summary`. These states measure what reached the drawing surface. A rendered frame can still have unreadable text or only a navigation bar. There were 0 timeouts and 0 page stops across 199 measured stages.

On [Facebook](https://www.facebook.com/), the first response showed a summary. Enabling scripts alone left 12 scripts missing. After **Load external**, the first content frame arrived in 3.05 seconds, measured from that permission change. The settled frame showed the site’s signed-out cookie dialog. Lumen reported 68 script executions, 0 missing scripts, 3 stylesheets and 14 raster draws. Estimated peak page-process memory was 47 MiB. This excludes the rest of the system. Neither consent nor sign-in was attempted. Password entry and account sessions are unsupported.

All 18 keyboard checks on MDN examples produced a visible change in the content rectangle. The review compared the screenshots before and after each action. A changed control does not validate the rest of the site. No real accounts or private data were used.

For the 96 readable visits that ended in a content or partial frame, the median time to the first content frame was 514 ms. The median peak page-process estimate for those visits was 4,244 KiB. One more readable page was a CSS shape exercise. The timing starts at the most recent navigation or permission change. It does not include earlier permission steps and cannot measure when a page becomes fully usable. These figures come from one run with changing network conditions and other activity on the test PC.

The review counted the Microsoft homepage and Mozilla Support as unavailable. Both sent a block or challenge notice that the renderer could draw. GitHub’s announcement appeared with an empty main section. The navigation labels on Franceinfo still overlap its headline. Le Monde’s masthead and article are now separate. The elitepvpers search returned the site as its first result. A separate direct visit required browser verification.

## Reproduction

From a prepared [development checkout](development.md), build an instrumented image and run the [live cases](../tools/web/cases.py). These commands overwrite build outputs, contact the listed public sites and send the two search terms. The survey enables only the permissions specified per visit. Run the normal build again to restore release images.

```powershell
python tools/build.py
python tools/build.py --quick --trace-apps
python tools/browser_matrix.py --live --accel whpx
```

Add `--case facebook` or repeat `--case` with other test names to narrow the list. The [survey tool](../tools/browser_matrix.py) writes `out/browser-survey.json`, `out/browser-survey.html` and the captures to `out`. This run produced 235 screenshots. Screenshots stay local. The notes below are from this run only. A new run can differ by region, network timing, server policy, website updates or available resources.

## Visit notes

**Default** uses the initial permissions. **JS** indicates the scripts step. **External** indicates the additional files step. **Input** indicates a keyboard exercise after the load. The status column gives the automatic result before manual review.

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
| [qemu](https://www.qemu.org) | Default | content | Layout issue | The title and description are visible on the red gradient. An oversized caption overlaps navigation, and the main photograph is missing. |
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
| [npm](https://www.npmjs.com) | Default | challenge | Unavailable | The server requested browser verification with HTTP 403. |
| [jquery](https://jquery.com) | Default | content | Readable | The site header, navigation and download button are readable. |
| [news](https://www.bbc.com/news) | Default | partial | Layout issue | Headlines appear in columns but most images are missing and one headline wraps into a narrow strip. |
| [france](https://www.service-public.fr) | Default | content | Readable | The French heading and first illustration are visible. A script warning remains and the menu clips at the edge. |
| [cern](https://home.cern) | Default | content | Layout issue | The site menu appears. The introductory text is almost invisible on a dark background. |
| [nasa](https://www.nasa.gov) | Default | content | Layout issue | A dark background, overlapping alternative text and controls obscure the headline and introduction. |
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
| [tailwind](https://tailwindcss.com) | Default | partial | Readable | The header, headline, text and actions appear. Some labels are crowded. |
| [vue guide](https://vuejs.org/guide/introduction.html) | JS | content | Readable | The introduction and version notice are legible, although the tab title changes to 404 after scripts run. |
| [mdn fr](https://developer.mozilla.org/fr/docs/Web/CSS) | Default | partial | Readable | The article heading, language notice and left column use separate space. Some inline links still break onto new lines. |
| [w3c accessibility](https://www.w3.org/WAI/) | Default | content | Readable | The blue site navigation, accessibility links and introductory sections are legible. |
| [webassembly](https://webassembly.org) | Default | content | Readable | The logo, tabs, definition and links appear. |
| [kotlin](https://kotlinlang.org) | Default | content | Layout issue | The main heading is white, but the subtitle has very low contrast against a black background. |
| [typescript](https://www.typescriptlang.org) | Default | partial | Readable | The main heading, navigation, button and code panel appear side by side. The page is partial. |
| [swift](https://www.swift.org) | Default | partial | Readable | A large centered headline is clear against a pale orange background. The branding is incomplete and there is a large gap above the text. |
| [node](https://nodejs.org/en) | JS | content | Readable | The heading and code sample appear in separate columns, with extra space above the heading. |
| [git](https://git-scm.com) | Default | content | Readable | The opening paragraphs, links and release panel are legible. The logo has low contrast. |
| [llvm](https://llvm.org) | Default | tls | Unavailable | The TLS 1.2 handshake lacks the required extended master secret. The browser refuses the connection. |
| [gentoo](https://www.gentoo.org) | Default | content | Layout issue | The visible navigation is a tall, mostly unstyled list. The logo appears as alternative text. |
| [arch](https://archlinux.org) | Default | content | Layout issue | The introduction displays in a narrow left column. The stacked upper menu is clipped and content overlaps below. |
| [ubuntu](https://ubuntu.com) | Default | content | Readable | The heading and download action appear with the expected accent color. Some header elements are displaced. |
| [gnome](https://www.gnome.org) | Default | partial | Layout issue | The menu overlaps near the top and the main laptop image is absent. |
| [kde](https://kde.org) | Default | content | Readable | A donation banner and introductory text appear with clear typography. |
| [blender](https://www.blender.org) | Default | challenge | Unavailable | The server returned a verification request with HTTP 403. |
| [videolan](https://www.videolan.org) | Default | content | Layout issue | The site navigation fills the screen as a mostly unstyled nested list. |
| [godot](https://godotengine.org) | Default | content | Readable | The heading, introductory text and version button render against blue. The top section is sparse. |
| [libreoffice](https://www.libreoffice.org) | Default | content | Layout issue | Menu columns collide with the logo and one another. Some labels are unreadable. |
| [xiph](https://xiph.org) | Default | content | Readable | Branding, side navigation and an opening paragraph appear. The row above the logo runs beyond the window. |
| [mozilla support](https://support.mozilla.org) | Default | text | Unavailable | A client challenge appears in text view. The requested support articles are absent. |
| [eff](https://www.eff.org) | Default | content | Readable | The headline, navigation and links are clear, with ample white space and a text logo. |
| [fsf](https://www.fsf.org) | Default | tls | Unavailable | The site rejected the TLS connection. |
| [mit cs](https://www.csail.mit.edu) | Default | content | Little content | Only the site identity is visible above a large black area. |
| [stanford](https://www.stanford.edu) | Default | partial | Little content | The site navigation and title appear above a large blank area. |
| [oxford](https://www.ox.ac.uk) | Default | challenge | Unavailable | The server requested browser verification with HTTP 403. |
| [europe](https://european-union.europa.eu/index_en) | Default | content | Little content | The flag, language and menu labels and site title are followed by empty space. |
| [wikipedia ja](https://ja.wikipedia.org/wiki/HTML) | Default | partial | Readable | The Japanese contents, language controls and article heading are visible. The page is partial. |
| [wikipedia es](https://es.wikipedia.org/wiki/CSS) | Default | partial | Readable | The Spanish links, heading and opening sentence appear. The page is partial. |
| [wikimedia](https://www.wikimedia.org) | Default | content | Readable | A welcome message and illustration are legible, with an empty area above. |
| [arxiv](https://arxiv.org) | Default | content | Readable | The introduction, archive selector and search options appear. Branding and some styles are missing. |
| [openstreetmap](https://www.openstreetmap.org) | Default | content | Little content | The header and a script requirement are visible. There is no map in this mode. |
| [github learning](https://skills.github.com) | Default | content | Little content | Only a link to the new destination appeared. |
| [mozilla developer](https://developer.mozilla.org/en-US/docs/Web/HTML) | Default | content | Readable | The contents, title and introduction use the available width. Breadcrumb labels run together. |
| [mdn color](https://mdn.github.io/dom-examples/auxclick/) | JS · Input | content | Readable | Activating the button changed the background to dark blue. The new random color made the button text hard to read. |
| [mdn dialog](https://mdn.github.io/dom-examples/htmldialogelement-basic/) | JS · Input | content | Readable | The button opened a centered modal with a dropdown and two actions above a dim background. |
| [mdn popover](https://mdn.github.io/dom-examples/popover-api/basic-declarative/) | Default · Input | content | Readable | Activation displayed a small centered popover above its controls. |
| [mdn blur](https://mdn.github.io/dom-examples/popover-api/blur-background/) | Default · Input | content | Readable | A box with its own heading and paragraph opened. The surrounding blur was absent. |
| [mdn auto](https://mdn.github.io/dom-examples/popover-api/multiple-auto/) | Default · Input | content | Readable | The first popover opened just below its button and the second button stayed beside it. |
| [mdn manual](https://mdn.github.io/dom-examples/popover-api/multiple-manual/) | Default · Input | content | Layout issue | The popover is visible, but four buttons stack vertically and the panel crosses a button edge. |
| [mdn nested](https://mdn.github.io/dom-examples/popover-api/nested-popovers/) | JS · Input | content | Readable | A menu appeared below the button with several options and a submenu label. |
| [mdn hint](https://mdn.github.io/dom-examples/popover-api/popover-hint/) | JS · Input | content | Layout issue | A menu with two options opened but overlapped the help text. |
| [mdn toast](https://mdn.github.io/dom-examples/popover-api/toast-popovers/) | JS · Input | content | Readable | The counter changed to one success and a green notification appeared. |
| [mdn greeting](https://mdn.github.io/learning-area/javascript/apis/client-side-storage/web-storage/personal-greeting.html) | JS · Input | content | Readable | The name entered in the field appeared in the heading and greeting. |
| [mdn dom](https://mdn.github.io/learning-area/javascript/apis/document-manipulation/dom-example-manipulated.html) | JS | content | Readable | The image and dynamically inserted message appeared. |
| [mdn prevent](https://mdn.github.io/learning-area/javascript/building-blocks/preventdefault/) | JS · Input | content | Readable | Submitting empty fields produced the validation message without leaving the page. |
| [mdn fetch](https://mdn.github.io/dom-examples/fetch/basic-fetch/) | JS | content | Readable | A script fetched the photograph and displayed purple and white flowers. |
| [mdn media](https://mdn.github.io/dom-examples/mediaquerylist/) | JS | content | Readable | The script reported a wide screen. The text is difficult to read on blue. |
| [mdn resize](https://mdn.github.io/dom-examples/resize-event/) | JS | content | Readable | The instructions and dimension labels are visible. This visit did not resize the window or verify the callback. |
| [mdn switch](https://mdn.github.io/learning-area/html/forms/toggle-switch-example/) | Default · Input | content | Readable | The toggle became orange and the state label changed to On. |
| [mdn spending](https://mdn.github.io/learning-area/html/tables/advanced/spending-record-finished.html) | Default | content | Readable | The table shows its caption, five columns, four purchases and total. |
| [mdn planets](https://mdn.github.io/learning-area/html/tables/planets-data/) | Default | content | Readable | The grouped table displays its column and row headers. The rightmost columns need horizontal scrolling. |
| [npr](https://text.npr.org) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [guardian](https://www.theguardian.com/international) | Default | partial | Layout issue | Headlines appear below a large blank strip. The partial page remained open. |
| [lemonde](https://www.lemonde.fr) | Default | partial | Readable | The masthead, section menu and first story are distinct. One header label is clipped on the right. The browser marks the document as partial. |
| [franceinfo](https://www.franceinfo.fr) | Default | partial | Layout issue | The headline and introduction appear beside a missing photograph. Stray menu text overlaps the article. |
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
| [mdn text](https://mdn.github.io/dom-examples/fetch/fetch-text/) | JS | content | Readable | A heading and three page links appear. This visit did not follow the links. |
| [mdn storage](https://mdn.github.io/dom-examples/web-storage/) | JS | content | Readable | The color and font controls, image selector and illustration appear. Storage stays inside the document. |
| [mdn verses](https://mdn.github.io/learning-area/javascript/apis/fetching-data/fetch-finish.html) | JS · Input | content | Readable | Selecting Verse 2 fetched and displayed a different stanza. |
| [mdn radius](https://mdn.github.io/dom-examples/resize-observer/resize-observer-border-radius.html) | JS | shapes | Readable | The CSS example drew a centered green rectangle with rounded corners. |
| [mdn products](https://mdn.github.io/learning-area/javascript/apis/fetching-data/can-store/) | JS · Input | content | Readable | The category went from All to Vegetables. The visit did not submit the filter. The product grid includes photographs. |
| [wikipedia de](https://de.wikipedia.org/wiki/Berlin) | Default | partial | Readable | The contents, location links and Berlin article heading appear on a partial page. |
| [europarl](https://www.europarl.europa.eu/portal/fr) | Default | http | Unavailable | The server refused the request with HTTP 403. |
| [meteo](https://meteofrance.com) | Default | content | Layout issue | Social links, a search control and warning links fill the top. The forecast and expected images are absent here. |
| [rfc](https://www.rfc-editor.org) | Default | content | Layout issue | A script warning and long navigation list take over the opening view. |
| [html spec](https://html.spec.whatwg.org/multipage/) | Default | partial | Readable | The standard heading, edition links and contents are legible, with a few links running together. |
| [debian fr](https://www.debian.org/index.fr.html) | Default | content | Layout issue | The logo and search field appear. A large empty banner and vertical menu push the main text below the window. |
| [npm docs](https://docs.npmjs.com) | Default | content | Readable | The logo, documentation heading and section links render, with two blank header buttons. |
| [gnu bash](https://www.gnu.org/software/bash/) | Default | content | Readable | A banner, branding and navigation are legible. The Bash section begins below this view. |
| [gog](https://www.gog.com) | JS | summary | Little content | The storefront remained a short French summary after scripts ran. |
| [fortnite](https://www.fortnite.com) | Default | challenge | Unavailable | The public website required browser verification and returned HTTP 403. No game client ran. |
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
| [solid](https://www.solidjs.com) | External | partial | Layout issue | The introductory paragraph and link are readable on a blue gradient. A large blank area remains, and the brand name is split from the logo. |
| [mdn svg](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/color) | Default | content | Readable | The article and side navigation are readable. The compatibility label has low contrast. |
| [mdn cascade](https://developer.mozilla.org/en-US/docs/Web/CSS/Guides/Cascade/Introduction) | Default | partial | Readable | The article heading, contents column and introduction display. Some breadcrumb text runs together and the page is partial. |
