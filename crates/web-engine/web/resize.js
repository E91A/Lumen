    class ResizeObserverSize {
        constructor(width, height, vertical) {
            this.inlineSize = vertical ? height : width;
            this.blockSize = vertical ? width : height;
            Object.freeze(this);
        }
    }

    class ResizeObserverEntry {
        constructor(target, metrics) {
            this.target = target;
            const vertical = /^vertical/.test(target._computed?.raw['writing-mode'] || '');
            const sizes = (w, h) => Object.freeze([new ResizeObserverSize(w, h, vertical)]);
            const [, , width, height, left = 0, top = 0, w = width, h = height] = metrics;
            this.contentRect = new DOMRectReadOnly(left, top, w, h);
            this.borderBoxSize = sizes(width, height);
            this.contentBoxSize = sizes(w, h);
            this.devicePixelContentBoxSize = this.contentBoxSize;
            Object.freeze(this);
        }
    }

    function measureResize(observer, element, link, read) {
        const metrics = read(element)?.metrics || [0, 0, 0, 0];
        const border = link.options === 'border-box';
        const width = border ? metrics[2] : (metrics[6] ?? metrics[2]);
        const height = border ? metrics[3] : (metrics[7] ?? metrics[3]);
        if ((link.width ?? 0) === width && (link.height ?? 0) === height) return;
        link.width = width;
        link.height = height;
        return new ResizeObserverEntry(element, metrics);
    }

    class ResizeObserver {
        constructor(callback) {
            registerObserver(this, callback, measureResize);
        }

        observe(element, options) {
            const box = options?.box ?? 'content-box';
            if (!['content-box', 'border-box', 'device-pixel-content-box'].includes(box))
                throw new TypeError('Unknown box');
            trackElement(this, element, box);
        }

        unobserve(element) {
            if (!(element instanceof Element)) throw new TypeError('Expected an Element');
            releaseElement(this, element);
        }

        disconnect() {
            releaseElement(this);
        }
    }

    define('ResizeObserver', ResizeObserver);
    define('ResizeObserverEntry', ResizeObserverEntry);
    define('ResizeObserverSize', ResizeObserverSize);
