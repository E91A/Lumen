    function observerMargin(value) {
        const parts = String(value ?? '0px')
            .trim()
            .split(/\s+/);
        if (
            parts.length > 4 ||
            parts.some(
                part =>
                    !/^[-+]?(?:\d+(?:\.\d+)?|\.\d+)(?:px|%)$/i.test(part) ||
                    !Number.isFinite(parseFloat(part))
            )
        )
            throw new DOMException('Expected one to four pixel or percentage margins', 'SyntaxError');
        const [top, right = top, bottom = top, left = right] = parts;
        return [top, right, bottom, left].map(s => parseFloat(s) + (s.endsWith('%') ? '%' : 'px'));
    }

    function observerThresholds(values) {
        const result = [];
        for (const item of Array.isArray(values) ||
        (values && typeof values === 'object' && values[Symbol.iterator])
            ? values
            : [values ?? 0]) {
            const value = Number(item);
            if (!Number.isFinite(value) || value < 0 || value > 1 || result.length >= 256)
                throw new RangeError('Invalid intersection thresholds');
            result.push(value);
        }
        if (!result.length) result.push(0);
        return Object.freeze(result.sort((a, b) => a - b));
    }

    function expandObserverRect(rect, margins) {
        const [t, r, b, l] = margins.map(m => parseFloat(m) * (m.endsWith('%') ? rect.width / 100 : 1));
        return new DOMRectReadOnly(
            rect.left - l,
            rect.top - t,
            Math.max(0, rect.width + l + r),
            Math.max(0, rect.height + t + b)
        );
    }

    function clipObserverRect(rect, clip, x = true, y = true) {
        const left = x ? Math.max(rect.left, clip.left) : rect.left;
        const top = y ? Math.max(rect.top, clip.top) : rect.top;
        const right = x ? Math.min(rect.right, clip.right) : rect.right;
        const bottom = y ? Math.min(rect.bottom, clip.bottom) : rect.bottom;
        if (left > right || top > bottom) return null;
        return new DOMRectReadOnly(left, top, right - left, bottom - top);
    }

    class IntersectionObserverEntry {
        constructor(data) {
            this.target = data.target;
            this.time = data.time;
            this.rootBounds = data.rootBounds;
            this.boundingClientRect = DOMRectReadOnly.fromRect(data.boundingClientRect);
            this.intersectionRect = data.intersectionRect ?? new DOMRectReadOnly();
            this.isIntersecting = !!data.isIntersecting;
            const area = this.boundingClientRect.width * this.boundingClientRect.height;
            this.intersectionRatio =
                area > 0
                    ? (this.intersectionRect.width * this.intersectionRect.height) / area
                    : Number(this.isIntersecting);
            Object.freeze(this);
        }
    }

    function measureIntersection(observer, target, link, read, time) {
        const info = observerInfo.get(observer);
        const root = observer.root;
        const local = root instanceof Element;
        const rootArea = local ? read(root)?.rect : new DOMRect(0, 0, page.width, page.height);
        const rootBounds = expandObserverRect(rootArea ?? new DOMRect(), info.margins);
        const rect = read(target)?.rect;
        let visible =
            rect && rootArea && (!local || (root !== target && root.contains(target))) ? rect : null;
        for (let node = target, depth = 0; visible && node && depth <= LIMIT.depth; depth++) {
            if (node._computed?.raw.position === 'fixed' || topLayers.has(node)) break;
            node = node.parentElement;
            if (!node || node === root || node === document.body || node === document.documentElement)
                break;
            const raw = node._computed?.raw;
            const x = raw?.['overflow-x'],
                y = raw?.['overflow-y'];
            if (!x && !y) continue;
            const boundary = read(node)?.rect;
            if (!boundary) continue;
            const cutX = x ? x !== 'visible' : y !== 'clip' && y !== 'visible';
            const cutY = y ? y !== 'visible' : x !== 'clip' && x !== 'visible';
            if (cutX || cutY)
                visible = clipObserverRect(
                    visible,
                    expandObserverRect(boundary, info.scrollMargins),
                    cutX,
                    cutY
                );
        }
        if (visible) visible = clipObserverRect(visible, rootBounds);
        const entry = new IntersectionObserverEntry({
            target,
            time,
            rootBounds,
            boundingClientRect: rect ?? new DOMRect(),
            intersectionRect: visible,
            isIntersecting: !!visible,
        });
        let index = 0;
        while (
            index < observer.thresholds.length &&
            entry.intersectionRatio >= observer.thresholds[index]
        )
            index++;
        if (link.index === index && link.intersecting === entry.isIntersecting) return;
        link.index = index;
        link.intersecting = entry.isIntersecting;
        return entry;
    }

    class IntersectionObserver {
        constructor(callback, options = {}) {
            const root = options?.root ?? null;
            if (root !== null && !(root instanceof Document) && !(root instanceof Element))
                throw new TypeError('Expected a root element or document');
            registerObserver(this, callback, measureIntersection);
            const info = observerInfo.get(this);
            info.margins = observerMargin(options?.rootMargin);
            info.scrollMargins = observerMargin(options?.scrollMargin);
            Object.defineProperties(this, {
                root: { value: root, enumerable: true },
                rootMargin: { value: info.margins.join(' '), enumerable: true },
                scrollMargin: { value: info.scrollMargins.join(' '), enumerable: true },
                thresholds: { value: observerThresholds(options?.threshold), enumerable: true },
            });
        }

        observe(element) {
            trackElement(this, element, null);
        }

        unobserve(element) {
            if (!(element instanceof Element)) throw new TypeError('Expected an Element');
            releaseElement(this, element);
        }

        disconnect() {
            releaseElement(this);
        }

        takeRecords() {
            return observerRecords(this);
        }
    }

    define('IntersectionObserver', IntersectionObserver);
    define('IntersectionObserverEntry', IntersectionObserverEntry);
