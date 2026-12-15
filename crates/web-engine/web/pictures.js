    const pictureNodes = new WeakMap();
    const pictureCache = new Map();
    const vectorSources = new WeakMap();

    const smallVectors = new Map();

    function imageCount() {
        if (page.pictureCount) return page.pictureCount;
        let count = 0;
        walk(document, node => {
            if (node.localName === 'img' || node.localName === 'svg') ++count;
            if (count === 12) return false;
        });
        page.pictureCount = Math.max(count, page.scripts && !page.local ? 4 : 1);
        return page.pictureCount;
    }

    function decodeImage(encoded, vector = false) {
        const value = port.image(encoded, vector, imageCount());
        if (!value) return null;
        return { id: value >>> 22, width: 1 + ((value >>> 11) & 2047), height: 1 + (value & 2047) };
    }

    function imageSource(src) {
        if (!page.images || !src || src.length > 163900) return null;
        if (pictureCache.has(src)) return pictureCache.get(src);
        if (pictureCache.size >= 12) return null;
        const match = /^data:image\/(?:jpeg|png|svg\+xml);base64,/i.exec(src);
        let value = null;
        if (match && page.dataImages) {
            value = decodeImage(src.slice(match[0].length).replace(/[ \r\n\t]/g, ''));
        } else if (page.dataImages && /^data:image\/svg\+xml(?:;charset=utf-8)?,/i.test(src)) {
            const raw = attempt(() => decodeURIComponent(src.slice(src.indexOf(',') + 1)));
            if (raw) value = decodeImage(raw, true);
        } else if (!page.local && src.length <= 480 && !src.toLowerCase().startsWith('data:')) {
            value = resource('IMAGE', src)
                .then(decodeImage)
                .catch(() => null);
        }
        pictureCache.set(src, value);
        return value;
    }

    function inlineVector(element, markup) {
        if (!element.hasAttribute('color') && /currentColor/i.test(markup)) {
            const color = (element._computed.ink & 0xffffff).toString(16).padStart(6, '0');
            markup = markup.replace(/^<svg\b/i, '<svg color="#' + color + '"');
        }
        if (smallVectors.has(markup)) return smallVectors.get(markup);
        const picture = decodeImage(markup, true);
        if (markup.length <= 2048 && smallVectors.size < 32) smallVectors.set(markup, picture);
        return picture;
    }

    function updateVector(element) {
        if (page.noStyle) return;
        const previous = pictureNodes.get(element);
        if (vectorSources.has(element)) {
            const picture = inlineVector(element, vectorSources.get(element));
            vectorSources.delete(element);
            pictureNodes.set(element, { complete: true, picture });
            return;
        }
        if (!page.scripts || !element.firstElementChild || element.ownerSVGElement) return;
        const markup = attempt(() => vectorMarkup(element));
        if (!markup || markup === previous?.markup) return;
        const picture = inlineVector(element, markup);
        pictureNodes.set(element, { complete: true, picture, markup });
    }

    function updateImage(element) {
        const src = (element.getAttribute('src') || '').trim();
        if (pictureNodes.get(element)?.src === src) return;
        const state = { src, complete: !src, picture: null };
        pictureNodes.set(element, state);
        if (!src) return;

        function complete(picture) {
            if (pictureNodes.get(element) !== state || element.getAttribute('src')?.trim() !== src)
                return;
            state.complete = true;
            state.picture = picture;
            dirty();
            element.dispatchEvent(new Event(picture ? 'load' : 'error'));
        }

        const value = imageSource(src);
        if (value instanceof Promise) {
            const pending = value.then(complete);
            if (page.scripts && element.getAttribute('loading') !== 'lazy') holdLoad(pending);
        } else complete(value);
    }

    function imageFilter(style, box) {
        if (!(box.picture || box.backdrop) || !style.raw.filter) return;
        const match = /^invert\(\s*(?:(\d*\.?\d+)(%)?)?\s*\)$/i.exec(style.raw.filter.trim());
        if (!match) return;
        const amount = match[1] == null ? 1 : Number(match[1]) / (match[2] ? 100 : 1);
        box.invert = Math.round(clamp(amount, 0, 1) * 255);
    }

    function imageMetrics(element, box) {
        const picture = pictureNodes.get(element)?.picture;
        if (!picture) return;
        const css = box.css;
        const size = css.size || [null, null];
        const dimension = name => {
            const value = element.getAttribute(name);
            if (!value || !/^\d{1,4}%?$/.test(value)) return null;
            return value.endsWith('%') ? value : Number(value);
        };
        let w = size[0] ?? dimension('width');
        const h = size[1] ?? dimension('height');
        if (w == null && h == null) w = picture.width;
        css.size = [w, h];
        if (!css.aspect) css.aspect = picture.width / picture.height;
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
