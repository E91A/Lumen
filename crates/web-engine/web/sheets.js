    const sheets = new WeakMap();
    const pendingSheets = new WeakMap();

    const packedSheets = new WeakMap();
    let retainedCSS = 0,
        selectedNames = '';

    function releaseSheet(el) {
        const previous = packedSheets.get(el);
        if (!previous) return;
        retainedCSS -= previous.byteLength;
        packedSheets.delete(el);
    }

    function detachSheet(el) {
        releaseSheet(el);
        pendingSheets.delete(el);
        sheets.delete(el);
    }

    function unpackStyles(source, keys) {
        const value = port.unpackStyles(source, keys, !page.scripts || !!page.reduceStyles);
        if (typeof value === 'object' && value !== null) {
            page.incomplete = true;
            return value.text;
        }
        return value;
    }

    function sheetText(el, source) {
        releaseSheet(el);
        if (typeof source === 'string') return source;
        const keys = pageKeys();
        const text = unpackStyles(source, keys);
        if (text === undefined) return null;
        if (page.scripts && retainedCSS + source.byteLength <= 384 * 1024 + 64) {
            retainedCSS += source.byteLength;
            if (!page.reduceStyles) selectedNames = keys;
            packedSheets.set(el, source);
        }
        return text;
    }

    function rulesOf(text) {
        const parts = [];
        let start = 0,
            quote = '',
            depth = 0;
        for (let i = 0; i < text.length && parts.length < LIMIT.styles; ++i) {
            const c = text[i];
            if (c === '\\') {
                i++;
                continue;
            }
            if (quote) {
                if (quote === c) quote = '';
                continue;
            }
            if (c === "'" || c === '"') {
                quote = c;
                continue;
            }
            if (c === '{') depth++;
            if (c === '}' && depth && !--depth) {
                parts.push({ cssText: text.slice(start, i + 1).trim() });
                start = i + 1;
            }
        }
        return parts;
    }

    function invalidateSheets() {
        page.sheetsChanged = true;
        dirty();
    }

    class CSSStyleSheet {
        constructor() {
            this.ownerNode = null;
            this.href = null;
            this._text = '';
            this._disabled = false;
        }

        get cssRules() {
            return (this._rules ??= rulesOf(this._text));
        }

        get disabled() {
            return this._disabled;
        }

        set disabled(value) {
            this._disabled = !!value;
            invalidateSheets();
        }

        insertRule(source, index = 0) {
            const rule = String(source);
            const list = this.cssRules;
            if (
                rule.length > 8192 ||
                !Number.isInteger(index) ||
                index < 0 ||
                index > list.length ||
                list.length >= LIMIT.styles ||
                rulesOf(rule).length !== 1
            )
                throw new RangeError('Invalid CSS rule');
            list.splice(index, 0, { cssText: rule });
            invalidateSheets();
            return index;
        }

        deleteRule(index) {
            const list = this.cssRules;
            if (!Number.isInteger(index) || index < 0 || index >= list.length)
                throw new RangeError('Unknown rule');
            list.splice(index, 1);
            invalidateSheets();
        }

        replaceSync(source) {
            if (this.ownerNode) throw new TypeError('Expected a constructed sheet');
            this._text = String(source);
            this._rules = null;
            invalidateSheets();
        }

        async replace(source) {
            this.replaceSync(source);
            return this;
        }

        _source() {
            return this._rules ? this._rules.map(r => r.cssText).join('\n') : this._text;
        }
    }

    function installSheet(el, source, href = null) {
        const sheet = new CSSStyleSheet();
        sheet.ownerNode = el;
        sheet.href = href;
        sheet._text = source;
        sheets.set(el, sheet);
        return sheet;
    }

    function linkedSheet(el) {
        if (el.localName !== 'link' || invalidAssets.has(el) || el.disabled) return null;
        const rel = el.rel.toLowerCase().split(/\s+/);
        const type = (el.getAttribute('type') || '').trim().toLowerCase();
        if (!rel.includes('stylesheet') || rel.includes('alternate') || (type && type !== 'text/css'))
            return null;
        const href = (el.getAttribute('href') || '').trim();
        if (!href) return null;
        if (dataCSS.test(href)) return { base: 'data:', url: href };
        return !page.local && el.href ? { base: el.href, url: el.href } : null;
    }

    function queueSheet(rules, cache, el) {
        if (offscreenMedia(el.media)) return;
        const link = linkedSheet(el);
        if (!link) return;
        const integrity = el.getAttribute('integrity') || '';
        const media = el.media;
        const cors = String(el.crossOrigin || '').toLowerCase();
        const previous = cache.get(link.url);
        const shared = previous && previous.integrity === integrity && previous.cors === cors;
        if (!page.scripts && !shadowCount && shared && previous.media === media) {
            if (previous === rules.at(-1)) return;
            previous.superseded = true;
        }
        const text = shared
            ? previous.text
            : resource('CSS', link.url, el, integrity).catch(() => null);
        const rule = { el, base: link.base, integrity, url: link.url, text, media, cors };
        if (page.scripts) pendingSheets.set(el, rule);
        rules.push(rule);
        if (link.url.startsWith('https:') && (previous || cache.size < LIMIT.resources))
            cache.set(link.url, rule);
    }

    function sheetChanged(el) {
        if (page.noStyle || !el.isConnected) return;
        if (el.localName === 'style') {
            invalidateSheets();
            if (page.inlineStyle) installSheet(el, el.textContent);
            return;
        }
        const next = linkedSheet(el);
        if (sheets.has(el)) invalidateSheets();
        if (!next) {
            detachSheet(el);
            return;
        }
        const old = sheets.get(el);
        const integrity = el.getAttribute('integrity') || '';
        if (old?._url === next.url && old._integrity === integrity) return;
        const current = pendingSheets.get(el);
        if (current?.url === next.url && current.integrity === integrity) return;
        detachSheet(el);
        const load = { url: next.url, integrity };
        pendingSheets.set(el, load);
        resource('CSS', next.url, el, integrity)
            .catch(() => null)
            .then(source => {
                if (pendingSheets.get(el) !== load || !el.isConnected) return;
                pendingSheets.delete(el);
                const text = source == null ? null : sheetText(el, source);
                if (text == null) {
                    el.dispatchEvent(new Event('error'));
                    return;
                }
                const sheet = installSheet(el, text, next.base);
                sheet._url = next.url;
                sheet._integrity = integrity;
                invalidateSheets();
                el.dispatchEvent(new Event('load'));
            });
    }

    function refreshSheets() {
        if (page.noStyle || !page.scripts) return;
        let update = false;
        if (page.checkKeys) {
            page.checkKeys = false;
            const keys = pageKeys();
            update = selectedNames !== keys;
            selectedNames = keys;
        }
        if (!page.sheetsChanged && !update) return;
        page.sheetsChanged = false;
        page.filteredMedia = false;
        styleReads = readRules = null;
        const previous = page.reduceStyles && lastStyles ? new Map(propertyRules) : null;
        if (!previous) lastStyles = null;
        page.stylesDirty = true;
        pendingAttributes.clear();
        propertyRules.clear();
        styleIndex.clear();
        mediaCache.clear();
        styles.length = 0;
        for (const key of Object.keys(interactions)) interactions[key] = false;
        for (const el of document.querySelectorAll('style,link')) {
            const sheet = sheets.get(el);
            const bytes = update && packedSheets.get(el);
            if (bytes && sheet && !sheet._rules) sheet._text = unpackStyles(bytes, selectedNames) ?? '';
            if (
                sheet &&
                !sheet.disabled &&
                !el.disabled &&
                (el.localName !== 'style' || page.inlineStyle)
            )
                applySheet(
                    sheet._source(),
                    el.media,
                    sheet.href,
                    importedSheets.get(sheet),
                    !sheet._rules && packedSheets.has(el)
                );
        }
        if (page.inlineStyle)
            for (const sheet of adopted) if (!sheet.disabled) addStyle(sheet._source());
        if (shadowCount) refreshComponents();
        if (previous && !sameRegisteredProperties(previous)) lastStyles = null;
    }

    let adopted = [];
    Object.defineProperty(Element.prototype, 'sheet', {
        get() {
            return sheets.get(this) || null;
        },
    });
    Object.defineProperty(Document.prototype, 'styleSheets', {
        get() {
            return this.querySelectorAll('style,link')
                .map(n => n.sheet)
                .filter(Boolean);
        },
    });
    Object.defineProperty(Document.prototype, 'adoptedStyleSheets', {
        get() {
            return adopted;
        },
        set(list) {
            adopted = sheetList(list);
            invalidateSheets();
        },
    });
    define('CSSStyleSheet', CSSStyleSheet);
