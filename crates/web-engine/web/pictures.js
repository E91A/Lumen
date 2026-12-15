    const pictureNodes = new WeakMap();
    const pictureCache = new Map();
    const vectorSources = new WeakMap();

    const smallVectors = new Map();

    function pictureURL(src, element) {
        if (!page.images || !src || src.length > 163900) return '';
        if (src.startsWith('blob:')) return objectImage(src) ? src : '';
        if (/^data:/i.test(src))
            return page.dataImages && /^data:image\/(?:jpeg|png|webp|gif|svg\+xml)[;,]/i.test(src)
                ? src
                : '';
        if (page.local || src.length > 480 || src.startsWith('#')) return '';
        const url = URL.parse(src, page.location.href);
        if (!url || url.protocol !== 'https:' || url.href.length > 480) return '';
        if (url.origin !== page.location.origin) {
            if (
                !page.externalImages ||
                element?.localName !== 'img' ||
                url.search ||
                url.hash ||
                !/\.(?:png|jpg|jpeg|webp|svg)$/.test(url.href) ||
                String(element.crossOrigin).toLowerCase() === 'use-credentials'
            )
                return '';
            for (const axis of ['width', 'height']) {
                const px = Number(element.getAttribute(axis));
                if (!Number.isInteger(px) || px < 16 || px > 8192) return '';
            }
        } else if (!permitNetwork('IMAGE')) return '';
        return url.href.split('#')[0];
    }

    function imageCount() {
        if (page.pictureCount) return page.pictureCount;
        let count = 0;
        const seen = new Set();
        walkTree(document, node => {
            if (node.localName === 'img') {
                const url = pictureNodes.get(node)?.url ?? pictureURL(imageChoice(node).src, node);
                if (!url || seen.has(url)) return;
                seen.add(url);
            } else if (node.localName !== 'svg') return;
            const width = Number(node.getAttribute('width'));
            const height = Number(node.getAttribute('height'));
            if (width > 0 && width <= 48 && height > 0 && height <= 48) return;
            ++count;
            if (count === 12) return false;
        });
        page.pictureCount = Math.max(count, page.scripts && !page.local ? 4 : 1);
        return page.pictureCount;
    }

    function decodeImage(encoded, vector = false, lookupOnly = false) {
        const value = port.image(
            encoded,
            vector,
            lookupOnly ? 0 : Math.max(imageCount(), page.imageBatch || 1)
        );
        if (!value) return null;
        return { id: value >>> 22, width: 1 + ((value >>> 11) & 2047), height: 1 + (value & 2047) };
    }

    const decodedObjects = new Set();

    function imageSource(src, element) {
        return requestImage(pictureURL(src, element), element);
    }

    function requestImage(src, element) {
        if (!src) return null;
        if (src.startsWith('blob:')) {
            const record = objectImage(src);
            if (!record) return null;
            if (record.picture !== undefined) return record.picture;
            record.picture = decodeImage(record.bytes.buffer, false, decodedObjects.size >= 12);
            if (record.picture) decodedObjects.add(record.picture.id);
            return record.picture;
        }
        if (pictureCache.has(src)) return pictureCache.get(src);
        if (pictureCache.size >= 12) return null;
        const match = /^data:image\/(?:jpeg|png|webp|gif|svg\+xml);base64,/i.exec(src);
        let value = null;
        if (match && page.dataImages) {
            value = decodeImage(src.slice(match[0].length).replace(/[ \r\n\t]/g, ''));
        } else if (page.dataImages && /^data:image\/svg\+xml(?:;charset=utf-8)?,/i.test(src)) {
            const raw = attempt(() => decodeURIComponent(src.slice(src.indexOf(',') + 1)));
            if (raw) value = decodeImage(raw, true);
        } else if (src.startsWith('https:')) {
            value = resource('IMAGE', src, element, '')
                .then(decodeImage)
                .catch(() => null);
        }
        if (value) pictureCache.set(src, value);
        return value;
    }

    function vectorInk(ink) {
        const hex = (ink & 0xffffff).toString(16).padStart(6, '0');
        const alpha = (ink >>> 24).toString(16).padStart(2, '0');
        return '#' + hex + (alpha === 'ff' ? '' : alpha);
    }

    function vectorColors(element, markup) {
        if (markup.includes('var(')) {
            const vars = element._computed.vars;
            let quota = 128;
            markup = markup.replace(
                /(\s(?:fill|stroke|color|stop-color)\s*=\s*)(["'])([^"'<>\n]{1,256})\2/gi,
                (original, start, quote, value) => {
                    if (!value.includes('var(') || --quota < 0) return original;
                    const ink = color(resolveVars(value, vars), -1);
                    if (ink === -1) return original;
                    return start + quote + vectorInk(ink) + quote;
                }
            );
        }
        if (!element.hasAttribute('color') && /currentColor/i.test(markup)) {
            const color = vectorInk(element._computed.ink);
            markup = markup.replace(/^<svg\b/i, '<svg color="' + color + '"');
        }
        return markup;
    }

    function inlineVector(markup) {
        if (smallVectors.has(markup)) return smallVectors.get(markup);
        const picture = decodeImage(markup, true);
        if (markup.length <= 2048 && smallVectors.size < 32) smallVectors.set(markup, picture);
        return picture;
    }

    function singleColorVector(raw) {
        if (raw.length > 8192 || !/^<svg\b[^>]*\sfill\s*=\s*['"](?:none|currentcolor)['"]/i.test(raw))
            return false;
        if (
            !/currentcolor/i.test(raw) ||
            /(?:<\s*(?:text|style|lineargradient|radialgradient|filter|mask|pattern|use|image)\b|\scolor\s*=|\b(?:fill|stroke|color|filter|mask)\s*:|\bvar\s*\()/i.test(
                raw
            )
        )
            return false;
        return !/\s(?:fill|stroke)\s*=\s*(?!\s*['"](?:none|currentcolor|inherit)['"])/i.test(raw);
    }

    function updateVector(element) {
        if (page.noStyle) return;
        const previous = pictureNodes.get(element);
        const source = vectorSources.get(element);
        let raw = source;
        if (!raw) {
            if (!page.scripts || !element.firstElementChild || element.ownerSVGElement) return;
            raw = attempt(() => vectorMarkup(element));
        }
        if (!raw) return;
        if (source && singleColorVector(raw)) {
            vectorSources.delete(element);
            pictureNodes.set(element, { complete: true, monochrome: true, picture: inlineVector(raw) });
            return;
        }
        const markup = source ? vectorColors(element, raw) : raw;
        if (markup === previous?.markup) return;
        const dynamic =
            !source || (raw.length <= 8192 && (/currentColor/i.test(raw) || raw.includes('var(')));
        if (!dynamic) vectorSources.delete(element);
        const picture = inlineVector(markup);
        pictureNodes.set(element, { complete: true, picture, markup: dynamic ? markup : undefined });
    }

    function imageChanged() {
        if (
            (!page.scripts || page.layoutReady) &&
            page.parsed &&
            !page.dirty &&
            (activeResource?.kind === 'IMAGE' || activeResource?.kind === 'XIMAGE')
        )
            deferPaint(90);
        dirty();
    }

    function updateImage(element, changed = false) {
        const old = pictureNodes.get(element);
        if (old && !changed) return;
        if (element.hasAttribute('srcset') || element.parentElement?.localName === 'picture')
            page.hasImageChoices = true;
        const { src, density } = imageChoice(element);
        const url = pictureURL(src, element);
        if (old?.url === url && old.src === src && old.density === density) return;
        const state = { src, url, density, complete: !src, picture: null };
        pictureNodes.set(element, state);
        if (!src) return;

        function complete(picture) {
            if (pictureNodes.get(element) !== state) return;
            state.complete = true;
            if (picture && density !== 1) {
                const scaled = n => clamp(Math.round(n / density), 1, 8192);
                state.picture = {
                    id: picture.id,
                    width: scaled(picture.width),
                    height: scaled(picture.height),
                };
            } else state.picture = picture;
            if (picture || page.scripts) imageChanged();
            element.dispatchEvent(new Event(picture ? 'load' : 'error'));
        }

        const value = requestImage(url, element);
        if (value instanceof Promise) {
            const pending = value.then(complete);
            if (page.scripts && element.getAttribute('loading') !== 'lazy') holdLoad(pending);
        } else complete(value);
    }

    function imageFilter(style, box) {
        if (!(box.picture || box.textures) || !style.raw.filter) return;
        const match = /^invert\(\s*(?:(\d*\.?\d+)(%)?)?\s*\)$/i.exec(style.raw.filter.trim());
        if (!match) return;
        const amount = match[1] == null ? 1 : Number(match[1]) / (match[2] ? 100 : 1);
        box.invert = Math.round(clamp(amount, 0, 1) * 255);
    }

    function imageMetrics(element, box) {
        const state = pictureNodes.get(element);
        const picture = state?.picture;
        if (!picture) return;
        if (state.monochrome) box.tint = element._computed.ink;
        const css = box.css;
        const raw = element._computed.raw;
        const size = css.size || [null, null];
        const dimension = name => {
            if (/^(?:auto|initial|unset)$/i.test(raw[name])) return null;
            const value = element.getAttribute(name);
            if (!value || !/^\d{1,4}%?$/.test(value)) return null;
            return value.endsWith('%') ? value : Number(value);
        };
        let w = size[0] ?? dimension('width');
        const h = size[1] ?? dimension('height');
        if (!css.aspect) css.aspect = picture.width / picture.height;
        if (w == null && h == null) w = picture.width;
        else if (w == null && typeof h === 'number' && h >= 0) w = h * css.aspect;
        css.size = [w, h];
        if (!css.max) css.max = ['100%', null];
        box.picture = picture.id;
        if (typeof w === 'string' && w.endsWith('%')) box.natural = picture.width;
    }

    for (const [name, key] of [
        ['naturalWidth', 'width'],
        ['naturalHeight', 'height'],
    ]) {
        Object.defineProperty(Element.prototype, name, {
            get() {
                return pictureNodes.get(this)?.picture?.[key] || 0;
            },
        });
    }
    Object.defineProperty(HTMLImageElement.prototype, 'currentSrc', {
        get() {
            return pictureNodes.get(this)?.url || '';
        },
    });

    Object.defineProperty(Element.prototype, 'complete', {
        get() {
            return pictureNodes.get(this)?.complete ?? !this.getAttribute('src');
        },
    });
    define(
        'Image',
        class Image extends HTMLImageElement {
            constructor(width, height) {
                super('img');
                if (width != null) this.setAttribute('width', width);
                if (height != null) this.setAttribute('height', height);
            }
        }
    );
