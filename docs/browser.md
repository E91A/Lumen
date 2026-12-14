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

Do not enter passwords, payment information or private content. This experimental browser is intended for public pages. It supports a restricted subset of search forms using HTTPS GET. There is no password manager, cookie jar, account session, POST support or file upload.

## Engine and compatibility

The isolated user process combines [QuickJS-NG 0.18.0](https://github.com/quickjs-ng/quickjs/releases/tag/v0.18.0) with a small DOM and event layer and [Taffy](https://docs.rs/taffy/0.16.1/taffy/) for layout. Its own bindings are [compiled with the same interpreter](https://quickjs-ng.github.io/quickjs/developer-guide/intro/) as part of the build. Only that embedded program uses the bytecode reader. Incoming website and file scripts are parsed as text in the guest. The interpreter uses no JIT. The interpreter supports modern language features. The surrounding web platform is partial.

- The parser supports headings, paragraphs, links, lists, forms, basic editable controls, inert templates, embedded SVG and selected [DOM APIs](https://dom.spec.whatwg.org/). Tab moves between controls. Shift + Tab goes back. Arrow keys move the text cursor.
- The CSS cascade includes combinators, variables, `calc`, `clamp`, `min`, `max`, `@supports`, width and height media queries, backgrounds, cropping, block layout, [Flexbox](https://www.w3.org/TR/css-flexbox-1/) and [Grid](https://www.w3.org/TR/css-grid-1/). Image decoders support a subset of PNG, JPEG and SVG. Image decoding happens in the page process.
- JavaScript covers classic scripts, limited [modules](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Guide/Modules) and import maps, promises, timers, event capture and bubbling, editable controls, [mutation observers](https://dom.spec.whatwg.org/#mutation-observers), live script lists, dynamic script insertion, stylesheet changes, UTF-8 conversion and restricted same-origin fetch.
- The kernel validates every incoming drawing command before rendering it inside the document rectangle. Browser chrome, navigation permission, network requests and user input remain kernel-owned. The page has a separate interface from Windows programs.
- A script interruption deadline and kernel watchdog bound processing time. A document can be stopped on memory pressure, rejected layout data, unsupported policy or a fault. Pages with no visible content may show a labeled summary of public metadata and links from the response.

![The offline converter after editing a value](screens/web-temperature.png)

There is no complete HTML5 tree builder, full CSS implementation, video or audio playback, canvas, web fonts, browser storage, arbitrary downloads, extensions or complete Unicode shaping. Sites such as Facebook can load initial CSS and run startup JavaScript while still failing to display their application. The login and feed are unsupported. A result for elitepvpers can resolve correctly and then return an HTTP 403 browser verification page. Lumen reports the refusal. It cannot complete [Cloudflare’s browser challenge](https://developers.cloudflare.com/cloudflare-challenges/reference/supported-browsers/).

## Network limits

The guest uses DHCP, DNS, IPv4, TCP and Rustls TLS 1.3. It needs a valid UTC clock for certificate checks. TLS uses the prerelease RustCrypto provider from [the network manifest](../crates/internet/Cargo.toml). The kernel restricts requests to public HTTPS addresses and checks the resolved peer. Unsupported ports, insecure schemes, credentials, non-public destinations and loopback are blocked. The request broker controls methods and headers.

Same-origin requests stay on the document’s [origin](https://developer.mozilla.org/en-US/docs/Web/Security/Same-origin_policy) across redirects. Optional third-party resources use exact URLs found in the initial document. The policy requires a named HTTPS host in a supported [Content Security Policy](https://www.w3.org/TR/CSP3/) directive and a compatible [CORS response](https://fetch.spec.whatwg.org/#cors-check). URLs with credentials, query strings, fragments and redirects are excluded. The browser implements only a subset of CSP. It declines active content for policies it cannot enforce.

Response headers are limited to 16 KiB. Ordinary responses have a 384 KiB cap on wire size and expanded bytes. Only the renderer can expand a larger gzip stylesheet, up to 2 MiB, into a 32 KiB sliding window. The matching rules may occupy up to 160 KiB. A document can issue up to 16 accepted subrequests. The limits intentionally leave some sites incomplete. Image and script data have separate type, size and execution checks.

## Reproduce the checks

`python tools/web_engine_test.py` checks the start page, converter, external HTML fixtures, script execution, forms, images, layouts, modules, timers and isolation from other processes. It verifies the source drive remains unchanged and runs a Windows EXE while a runaway script is interrupted. `python tools/native_test.py --live` additionally requests the public IANA home page over HTTPS and checks native network release. Only the latter command uses the public web.
