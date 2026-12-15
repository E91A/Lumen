# Browser

Press **Ctrl + B** to open Browser. The start page and `lumen://convert` run entirely inside Lumen. Select **Enable web** if a supported network card is attached. Press **Ctrl + L**, type a domain or search terms and press Enter. To search for a word that looks like an address, start with `?`. Keyword queries go to [DuckDuckGo Lite](https://duckduckgo.com/duckduckgo-help-pages/features/non-javascript/) only after submission. Press Esc to interrupt navigation, or Alt + Left or Right for history.

![The start page](screens/web-start.png)

## Permissions

| Source | Behavior |
| --- | --- |
| Start page and converter | Bundled HTML, CSS and JavaScript. No network resources. |
| Local HTML | A UTF-8 snapshot of up to 160 KiB. Scripts start off. No local files or network requests from the page. |
| Native HTTPS | Public sites over a supported Ethernet adapter after **Enable web**. Scripts and third-party resources start off. |
| Optional Windows reader | Host fetches and simplifies text and links over a private VM transport. It never executes a page script. |

**Run scripts** restarts an eligible document from its original bytes in a fresh process. **Stop scripts** disables the current document’s scripts. **Load external** is a separate choice for eligible stylesheets and scripts referenced in the authenticated HTML. It contacts third-party servers and can disclose the page’s origin and your IP address. Remote scripts require both permissions when served by a third party. **Block external** reverses the second choice. Navigation, refresh and closing the browser discard these grants. **Text view** opens a simplified copy when available. Turning web access off closes connections and releases the client’s memory.

For a script-driven public page such as [Facebook](https://www.facebook.com/), open `www.facebook.com` and choose **Run scripts**, then **Load external** for this visit. The first view may say **Scripts are off**. The second may say **External files are off**. Once those files arrive, Lumen can render the site’s signed-out cookie dialog. Use the wheel over the dialog to scroll. Closing or navigating away clears the page. A different regional response, new script bundle or a restrictive policy can change the outcome.

Do not enter passwords, payment information or private content. This experimental browser is intended for public pages. It supports a restricted subset of search forms using HTTPS GET. There is no password manager, cookie jar, account session, POST support or file upload.

## Engine and compatibility

The isolated user process combines [QuickJS-NG 0.18.0](https://github.com/quickjs-ng/quickjs/releases/tag/v0.18.0) with a small DOM and event layer and [Taffy](https://docs.rs/taffy/0.16.1/taffy/) for layout. Its own bindings are [compiled with the same interpreter](https://quickjs-ng.github.io/quickjs/developer-guide/intro/) as part of the build. Only that embedded program uses the bytecode reader. Incoming website and file scripts are parsed as text in the guest. The interpreter runs modern JavaScript without a JIT. Support for browser APIs varies by feature.

- The parser supports headings, paragraphs, links, lists, forms, basic editable controls, inert templates, embedded SVG and selected [DOM APIs](https://dom.spec.whatwg.org/). Tables support row and column spans. Local fragment links, `details`, [popovers](https://html.spec.whatwg.org/multipage/popover.html) and [modal dialogs](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element) have keyboard interaction. Tab moves between controls. Shift + Tab goes back. Arrow keys move the text cursor. With a [select menu](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element) focused, press Enter to open it. Use the arrow keys to highlight an option, Enter to choose it or Esc to cancel. You can also click an option or type the start of its label.
- The CSS cascade includes combinators, variables, `calc`, `clamp`, `min`, `max`, `@supports`, width and height media queries, backgrounds, cropping, block layout, [Flexbox](https://www.w3.org/TR/css-flexbox-1/) and [Grid](https://www.w3.org/TR/css-grid-1/) with bounded named areas, spans and explicit tracks. `display: contents` allows nested items to participate in the parent layout. Inline labels preserve their padding and backgrounds inside paragraphs. Pinned panels outside the visible area can be skipped on pages with scripts off.
- CSS colors include named colors, RGB, HSL, HWB, [OKLab, OKLCH and sRGB](https://www.w3.org/TR/css-color-4/), calculated components and [mixing in sRGB](https://www.w3.org/TR/css-color-5/#color-mix). Inherited colors use the parent’s computed result.
- Backgrounds support up to three [linear or radial gradients](https://www.w3.org/TR/css-images-3/#gradients), each with up to eight stops. They can sit in front of or behind an image. Straight horizontal and vertical ramps use strips of up to 256 samples. Other gradients use grids of up to 64 × 64 samples to limit memory use. Sharp transitions can look soft, and a full raster budget can reduce a gradient to its center color.
- The page process decodes PNG, JPEG, still [WebP](https://www.rfc-editor.org/rfc/rfc9649.html), the first frame of [GIF](https://www.w3.org/Graphics/GIF/spec-gif89a.txt) and a limited, inert subset of SVG. CSS masks and image crops reuse decoded pixels. Single-color SVG icons can share a shape across different foreground colors. SVG elements made by scripts inherit foreground colors, with presentation attributes and CSS applied in cascade order. Larger images can look soft after downsampling.
- JavaScript covers classic scripts, limited [modules](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Guide/Modules) and import maps, promises, timers, event capture and bubbling, editable controls, [mutation observers](https://dom.spec.whatwg.org/#mutation-observers), live script lists, dynamic script insertion, stylesheet changes, UTF-8 conversion and restricted same-origin fetch. [Resize observers](https://www.w3.org/TR/resize-observer/) and [intersection observers](https://www.w3.org/TR/intersection-observer/) can receive updates after layout. The page can scroll the main document and a limited number of nested regions.
- A subset of the [internationalization API](https://tc39.es/ecma402/) covers English and French numbers, currencies, dates, lists and plural forms. Date formatting is limited to the Gregorian calendar and UTC. Locale negotiation and display names are incomplete.
- HTTPS `fetch` accepts uncredentialed GET requests for text, JSON or supported images. The [Blob API](https://www.w3.org/TR/FileAPI/) exposes image bytes without a round trip through base64. A document can retain up to 32 object URLs and 512 KiB of associated bytes. Pages subject to a CSP cannot use blob URLs to load resources.
- Script [history](https://html.spec.whatwg.org/multipage/nav-history-apis.html) keeps up to 16 same-document entries. The browser address bar continues to show the original authenticated navigation. [Web Storage](https://html.spec.whatwg.org/multipage/webstorage.html) is document-local with at most 128 entries and 8,192 UTF-16 code units in each store. Reloading discards this data. No website receives access to the profile disk.
- The kernel validates every incoming drawing command before rendering it inside the document rectangle. Browser chrome, navigation permission, network requests and user input remain kernel-owned. The page has a separate interface from Windows programs.
- A script interruption deadline and kernel watchdog bound processing time. A document can be stopped on memory pressure, rejected layout data, unsupported policy or a fault. Pages with no visible content may show a labeled summary of public metadata and links from the response.

![The offline converter after editing a value](screens/web-temperature.png)

There is no complete HTML5 tree builder, full CSS implementation, video or audio playback, canvas, web fonts, persistent website storage, arbitrary downloads, extensions or complete Unicode shaping. Facebook account sign-in and the authenticated feed remain unsupported. A result for elitepvpers can resolve correctly and then return an HTTP 403 browser verification page. Lumen reports the refusal. It cannot complete [Cloudflare’s browser challenge](https://developers.cloudflare.com/cloudflare-challenges/reference/supported-browsers/).

## Network limits

The guest uses DHCP, DNS, IPv4, TCP and Rustls. It prefers TLS 1.3. For sites offering [TLS 1.2](https://www.rfc-editor.org/rfc/rfc9325.html#section-4.2), the client requires ECDHE, AES-GCM and the [extended master secret](https://www.rfc-editor.org/rfc/rfc7627.html). The same certificate and hostname checks apply in both versions. A valid UTC clock is required. TLS uses the prerelease RustCrypto provider from [the network manifest](../crates/internet/Cargo.toml). The kernel restricts requests to public HTTPS addresses and checks the resolved peer. Unsupported ports, insecure schemes, credentials, non-public destinations and loopback are blocked. The request broker controls methods and headers.

Same-origin requests stay on the document’s [origin](https://developer.mozilla.org/en-US/docs/Web/Security/Same-origin_policy) across redirects. Optional third-party resources use exact URLs found in the initial document. The policy requires a named HTTPS host in a supported [Content Security Policy](https://www.w3.org/TR/CSP3/) directive and a compatible [CORS response](https://fetch.spec.whatwg.org/#cors-check). URLs with credentials, query strings, fragments and redirects are excluded. The browser implements only a subset of CSP. It declines active content for policies it cannot enforce.

Response headers are capped at 16 KiB. One document may issue up to 24 resource requests. The following limits apply separately to wire data, decompressed output and retained page content.

| Resource | Wire limit | Further limits |
| --- | ---: | --- |
| HTML, identity or gzip | 1 MiB | Up to 3.5 MiB after decompression. Uncompressed HTML must fit the wire limit. |
| Gzip JavaScript | 1.25 MiB | Up to 5 MiB per script. Native page scripts run inside the guest’s page process. |
| Gzip CSS | 384 KiB | Up to 2 MiB through a 32 KiB rolling buffer. Matched rules occupy at most 320 KiB per sheet when scripts are off and 160 KiB when they are on. |
| Network images | 384 KiB | The encoded image file must fit 120 KiB after HTTP decompression. Each edge is at most 2,048 pixels. JPEG allows 524,288 pixels and PNG, WebP and GIF each allow 196,608. The display cache shares 384 KiB. |
| Other resources | 384 KiB | Smaller per-type limits apply, including 160 KiB for fetched text and uncompressed CSS. |

Pending scripts and styles take priority over images. Repeated links to the same stylesheet with matching security settings share one request. The renderer groups closely spaced resource updates into one redraw while keeping user input responsive. An unrequested lower-priority image can lose its slot to a newly discovered script. A large stylesheet is checked before use, including its gzip length and checksum. The engine considers one selector at a time, skips selectors that cannot match the current document and preserves complete rules when the output fills up. For supported [subresource integrity](https://www.w3.org/TR/sri/) metadata, the strongest supported digest is checked against the original decoded resource. The engine parses declarations when a rule first matches. It indexes up to 1,536 selectors per remote document with scripts off and 2,048 with scripts on. With scripts off, the renderer skips print-only downloads, can defer inactive media rules until a resize and skips styling elements past the drawing limit. A page may be incomplete even when the network returns every resource.

The page heap starts at 512 KiB and grows in 256 KiB blocks. Its base 13 MiB ceiling increases for large input and explicitly enabled resources. Remote scripts allow up to 48 MiB, or 60 MiB with external files. Physical memory is committed as needed. The guest can reduce these limits when free memory is scarce. A stopped page can be retried in text view.

## Reproduce the checks

`python tools/web_engine_test.py` checks the start page, converter, external HTML fixtures, script execution, forms, images, layouts, modules, timers and isolation from other processes. It verifies the source drive remains unchanged and runs a Windows EXE while a runaway script is interrupted. `python tools/native_test.py --live` additionally requests the public IANA home page over HTTPS and checks native network release. Of these two checks, only the latter uses the public web.

For the larger test, see the [signed-out page survey](browser-results.md). It documents the image, settings, permission changes, screenshots and manual review criteria. The gallery stays in the local build directory. The survey is separate from the repeatable verification suite because public pages and server responses change.
