    class DOMRectReadOnly {
        constructor(x = 0, y = 0, width = 0, height = 0) {
            for (const [k, v] of Object.entries({ x, y, width, height }))
                Object.defineProperty(this, k, {
                    value: Number(v),
                    writable: new.target === DOMRect,
                    enumerable: true,
                });
        }

        static fromRect(rect = {}) {
            return new this(rect.x, rect.y, rect.width, rect.height);
        }

        get left() {
            return Math.min(this.x, this.x + this.width);
        }

        get top() {
            return Math.min(this.y, this.y + this.height);
        }

        get right() {
            return Math.max(this.x, this.x + this.width);
        }

        get bottom() {
            return Math.max(this.y, this.y + this.height);
        }

        toJSON() {
            const { x, y, width, height, top, right, bottom, left } = this;
            return { x, y, width, height, top, right, bottom, left };
        }
    }

    class DOMRect extends DOMRectReadOnly {}

    function elementRect(el) {
        if (!el.isConnected) return null;
        const rect = port.bounds(el._id);
        if (rect) return new DOMRect(rect[0], rect[1], rect[2], rect[3]);
        if (el === document.documentElement || el === document.body)
            return new DOMRect(0, 0, page.width, page.height);
        return null;
    }

    Object.assign(Element.prototype, {
        getBoundingClientRect() {
            return elementRect(this) || new DOMRect();
        },
        getClientRects() {
            const list = new NodeList();
            const rect = elementRect(this);
            if (rect) list.push(rect);
            return list;
        },
    });
    for (const dim of ['Width', 'Height']) {
        const field = dim.toLowerCase();
        Object.defineProperties(Element.prototype, {
            ['offset' + dim]: {
                get() {
                    return elementRect(this)?.[field] || 0;
                },
            },
            ['client' + dim]: {
                get() {
                    if (this === document.documentElement) return page[field];
                    const size = elementRect(this)?.[field] || 0;
                    return Math.max(0, size - 2 * (this._computed?.geometry?.border || 0));
                },
            },
            ['scroll' + dim]: {
                get() {
                    const size = this['client' + dim];
                    if (this === document.documentElement)
                        return Math.max(size, document.body['offset' + dim]);
                    return size;
                },
            },
        });
    }
    for (const side of ['Left', 'Top']) {
        const axis = side === 'Left' ? 'x' : 'y';
        Object.defineProperty(Element.prototype, 'offset' + side, {
            get() {
                const rect = elementRect(this);
                if (!rect || this === document.body) return 0;
                const origin = this.offsetParent;
                return (
                    rect[axis] -
                    (origin && origin !== document.body ? elementRect(origin)?.[axis] || 0 : 0)
                );
            },
        });
    }
    Object.defineProperty(Element.prototype, 'offsetParent', {
        get() {
            if (!this.isConnected || this === document.body || this === document.documentElement)
                return null;
            for (let el = this.parentElement; el; el = el.parentElement) {
                const pos = el._computed?.raw.position;
                if (el === document.body || (pos && pos !== 'static')) return el;
            }
            return null;
        },
    });

    define('DOMRect', DOMRect);
    define('DOMRectReadOnly', DOMRectReadOnly);
    define('top', globalThis);
    define('parent', globalThis);
    define('frameElement', null);
    define(
        'screen',
        Object.freeze({
            get width() {
                return page.width;
            },
            get height() {
                return page.height;
            },
            get availWidth() {
                return page.width;
            },
            get availHeight() {
                return page.height;
            },
            colorDepth: 24,
            pixelDepth: 24,
        })
    );
