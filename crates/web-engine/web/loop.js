    function submitHome() {
        if (!page.local || page.location.href !== 'lumen://home') return;
        const query = document.getElementById('filter')?.value?.trim();
        if (query && !port.request('QUERY ' + query, 0)) {
            document.getElementById('search').textContent = 'Shorten your search and try again';
            dirty();
        }
    }

    function localFragment(url) {
        const pos = url.indexOf('#');
        if (pos < 0 || url.slice(0, pos) !== page.baseURL) return null;
        return url.slice(pos + 1);
    }

    function revealFragment(name) {
        if (name === null) return;

        function find(value) {
            return (
                document.getElementById(value) ||
                walk(document, n => {
                    if (n.localName === 'a' && n.getAttribute('name') === value) return false;
                })
            );
        }

        let target = name ? find(name) : document.body;
        if (!target && name.includes('%')) {
            const decoded = attempt(() => decodeURIComponent(name));
            if (decoded) target = find(decoded);
        }
        if (!target && name.toLowerCase() === 'top') target = document.body;
        if (!target || !insideModal(target)) return;
        for (let node = target.parentElement; node; node = node.parentElement) {
            if (closedDetails(node)) node.open = true;
        }
        page.destination = target;
        dirty();
    }

    function viewport(width, height, dark) {
        mediaCache.clear();
        lastStyles = readRules = null;
        page.stylesDirty = true;
        page.width = Number(width);
        page.height = Number(height);
        page.dark = dark === '1';
        updateMedia();
        define('innerWidth', page.width);
        define('innerHeight', page.height);
        define('devicePixelRatio', 1);
        for (const list of lists) list.update();
        dirty();
    }

    let reportNavigation;
    let loadCount = 0,
        contentReady = false,
        finished = false;

    function holdLoad(promise) {
        if (finished) return;
        ++loadCount;
        const release = () => {
            --loadCount;
            maybeLoad();
        };
        promise.then(release, release);
    }

    function readyState(name) {
        document.readyState = name;
        document.dispatchEvent(new Event('readystatechange'));
    }

    function maybeLoad() {
        if (finished || !contentReady || loadCount) return;
        finished = true;
        recordNavigation('domComplete');
        readyState('complete');
        recordNavigation('loadEventStart');
        globalThis.dispatchEvent(new Event('load'));
        if (page.scripts) attempt(() => document.body.onload?.());
        recordNavigation('loadEventEnd');
        reportNavigation?.();
        assetReport();
        if (information.visible) dirty();
    }

    function assetReport() {
        port.request(
            'REPORT ' +
                [
                    stats.ready,
                    stats.missing,
                    stats.reference,
                    stats.type,
                    stats.other,
                    stats.sheets,
                    stats.unavailable,
                    information.links.length,
                    stats.failed,
                    stats.reason,
                    stats.modules,
                    stats.rejectedModules,
                    stats.moduleStage,
                ].join(' '),
            0
        );
    }

    async function populate(html, mode, url, fields) {
        page.location = pageLocation(new URL(url));
        page.baseURL = page.location.href.split('#')[0];
        page.local = mode === 'LOCAL' || page.location.protocol === 'lumen:';
        permissions(mode, fields);
        page.language = fields[12] === '1' ? 'fr-FR' : 'en-US';
        if (page.scripts) {
            installHistory();
            installStorage();
            installIntl();
            installGeometry();
            reportNavigation = installPerformance();
        } else define('location', page.location);
        document = new HTMLDocument();
        define('document', document);
        installNavigator();
        port.stage(10);
        const elements = parseHTML(html, document.body);
        readInformation(elements);
        port.stage(11);
        const rules = [];
        const linked = new Map();
        const scripts = [];
        const handlers =
            page.handlers && allowed & rights.evaluate
                ? new Set([
                      'onclick',
                      'onbeforeinput',
                      'onfocus',
                      'onblur',
                      'onkeyup',
                      'oninput',
                      'onchange',
                      'onkeydown',
                      'onsubmit',
                      'onload',
                  ])
                : null;

        if (
            elements.some(
                n =>
                    n.localName === 'meta' &&
                    treeRoot(n) === document &&
                    n.getAttribute('http-equiv')?.trim().toLowerCase() === 'content-security-policy'
            )
        ) {
            page.scripts = false;
            page.noStyle = true;
            page.canRun = page.canLoadExternal = false;
            page.external = page.externalImages = false;
            page.images = false;
        }
        page.reduceStyles = page.scripts && !page.local && lastId > 512;
        if (page.reduceStyles) selectedNames = pageKeys();
        for (const e of elements) {
            if (page.noStyle) continue;
            if (!page.scripts && e.localName !== 'style' && e.localName !== 'link') continue;
            if (!e.isConnected) continue;
            if (page.inlineStyle && e.localName === 'style') {
                rules.push({ el: e, text: e.textContent, media: e.getAttribute('media') });

                if (!page.scripts) for (const n of e.childNodes) if (n.nodeType === 3) n.data = '';
            }
            if (e.localName === 'link') queueSheet(rules, linked, e);
            if (!page.scripts) continue;
            if (e.localName === 'script') queueScript(e, scripts);
            if (!handlers) continue;
            for (const attr in e._attributes) {
                if (!handlers.has(attr)) continue;
                const code = e._attributes[attr];
                if (code) e[attr] = attempt(() => Function('event', code));
            }
        }
        linked.clear();
        html = null;
        for (const e of elements) {
            if (imageElement(e) && e.isConnected) updateImage(e);
        }
        scanningResources = false;
        pump();
        port.stage(12);
        const batchStyles = lastId > 512 && rules.some(rule => rule.url);
        const sheetDelay = lastId > 3072 && rules.length >= 8 ? 850 : 300;
        if (batchStyles) deferPaint(sheetDelay);
        for (const rule of rules) {
            if (rule.superseded) continue;
            const source = typeof rule.text === 'string' ? rule.text : await rule.text;
            const text = source == null ? null : sheetText(rule.el, source);
            const scoped = shadowCount && shadowByRoot.has(treeRoot(rule.el));
            const pending = !scoped && readImports(text, rule.base, rule.media);
            const imports = pending ? await pending : null;
            if ((page.scripts || scoped) && text != null) {
                const sheet = installSheet(rule.el, text, rule.base);
                if (imports?.length) importedSheets.set(sheet, imports);
                sheet._url = rule.url;
                sheet._integrity = rule.integrity;
            }
            if (text) {
                stats.sheets += 1 + (imports?.length ?? 0);
                if (!scoped)
                    applySheet(text, rule.media, rule.base, imports, typeof source !== 'string');
            } else stats.unavailable++;
            if (rule.url) rule.received = text != null;
            rule.text = null;
            dirty();
            if (batchStyles) deferPaint(sheetDelay);
        }
        if (shadowCount && !page.noStyle) refreshComponents();
        if (!page.reduceStyles) candidates = undefined;
        paintDeadline = 0;
        page.parsed = true;
        port.stage(13);
        if (scripts.length) await runScripts(scripts, { defer: false, initial: true });
        if (page.scripts)
            for (const rule of rules) {
                if (!rule.url || pendingSheets.get(rule.el) !== rule) continue;
                pendingSheets.delete(rule.el);
                if (rule.el.isConnected)
                    rule.el.dispatchEvent(new Event(rule.received ? 'load' : 'error'));
            }
        recordNavigation('domInteractive');
        readyState('interactive');
        if (scripts.length) await runScripts(scripts, { defer: true, initial: true });
        recordNavigation('domContentLoadedEventStart');
        document.dispatchEvent(new Event('DOMContentLoaded', { bubbles: true }));
        recordNavigation('domContentLoadedEventEnd');
        page.loaded = true;
        contentReady = true;
        if (loadCount) assetReport();
        maybeLoad();
        dirty();
    }

    let rejected = false;

    function dispatch(input, payload) {
        if (input === undefined) {
            if (rejected) throw new RangeError('This document could not be loaded');
            finishTurn();
            return;
        }
        beginTurn();
        if (typeof input !== 'string') {
            const bytes = new Uint8Array(input);
            let at = 6,
                id = 0;
            while (at < 17 && bytes[at] >= 48 && bytes[at] <= 57) id = id * 10 + bytes[at++] - 48;
            if (bytes[at] !== 10 || !id) throw new TypeError('Invalid sheet response');
            resourceReady(id, true, input);
            return;
        }
        const split = input.indexOf('\n');
        const fields = (split < 0 ? input : input.slice(0, split)).split('\t');
        const content = split < 0 ? '' : input.slice(split + 1);
        if (
            ['KEY', 'BLUR', 'CLICK', 'HOVER'].includes(fields[0]) &&
            summaryInput(fields[0], content, fields[1])
        )
            return;
        if (page.parsed && ['CLICK', 'KEY', 'RESIZE', 'BLUR', 'SCROLL', 'HOVER'].includes(fields[0])) {
            inputTurn = true;
            paintDeadline = 0;
            typingUntil = 0;
        }
        switch (fields[0]) {
            case 'LOAD':
                viewport(fields[1], fields[2], fields[3]);
                populate(payload ?? content, fields[4], fields[5], fields).catch(() => {
                    rejected = true;
                });
                break;
            case 'RESIZE':
                viewport(fields[1], fields[2], fields[3]);
                responsiveImages();
                globalThis.dispatchEvent(new Event('resize'));
                break;
            case 'SCROLL':
                syncScroll(fields);
                measurePending = true;
                break;
            case 'CLICK':
                activated = true;
                withActivation(() => {
                    if (pickerClick(Number(fields[1]))) return;
                    activate(
                        nodes.get(Number(fields[1])),
                        fields[2] ? Number(fields[2]) : undefined,
                        false,
                        true,
                        { clientX: Number(fields[3]) || 0, clientY: Number(fields[4]) || 0 }
                    );
                });
                break;
            case 'HOVER': {
                const now = nodes.get(Number(fields[1])) || null;
                if (picker) {
                    if (now?.localName === 'option' && picker.highlight !== now) {
                        picker.highlight = now;
                        dirty();
                    }
                    break;
                }
                if (now !== page.hovered) {
                    if (interactions.hover) {
                        const idle =
                            !page.dirty && !pendingStyles && !page.stylesDirty && !page.statesDirty;
                        restyle(page.hovered, now);
                        page.hoverOnly = idle;
                    }
                    const from = page.hovered;
                    page.hovered = now;
                    if (page.scripts)
                        movePointer(from, now, {
                            clientX: Number(fields[2]) || 0,
                            clientY: Number(fields[3]) || 0,
                        });
                }
                break;
            }
            case 'BLUR':
                closePicker();
                focus(null);
                break;
            case 'KEY':
                if (content === 'Enter' || (content === '/' && !editable(focusTarget)))
                    activated = true;
                if (content === 'Enter')
                    withActivation(() =>
                        keyInput(content, Number(fields[1]) || 0, Number(fields[2]) || 0)
                    );
                else keyInput(content, Number(fields[1]) || 0, Number(fields[2]) || 0);
                break;
            case 'TIMER':
                wakePage();
                break;
            case 'SCRIPT':
                resourceReady(Number(fields[1]), typeof payload === 'string', payload);
                break;
            case 'SHEET':
                resourceReady(Number(fields[1]), false, '');
                break;
            case 'BINARY':
                resourceReady(
                    Number(fields[1]),
                    payload instanceof ArrayBuffer,
                    payload,
                    fields[2] || '',
                    Number(fields[3] || 0),
                    Number(fields[4] || 0)
                );
                break;
            case 'RESOURCE':
                resourceReady(
                    Number(fields[1]),
                    fields[2] === '1',
                    content,
                    fields[3] === 'application/json' ? fields[3] : null
                );
                break;
            default:
                throw new TypeError('Unknown message');
        }
    }

    dispatch.importModule = importModule;
    return dispatch;
})();
