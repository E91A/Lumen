    const scrollable = new Map();
    const viewOffsets = { x: 0, y: 0, panels: new Map() };
    const origin = Object.freeze({ x: 0, y: 0 });

    function scrollPosition(el) {
        if (el === globalThis || el === document.documentElement) return viewOffsets;
        return viewOffsets.panels.get(el._id) ?? origin;
    }

    function scrollPage(el, add, left, top) {
        const previous = scrollPosition(el);
        if (left && typeof left === 'object') {
            top = left.top;
            left = left.left;
        }
        const value = (input, old, max) =>
            input === undefined
                ? old
                : Math.trunc(clamp((add ? old : 0) + (Number(input) || 0), 0, max));
        const x = value(left, previous.x, 8192);
        const y = value(top, previous.y, 120000);
        if (x === previous.x && y === previous.y) return;
        const id = el === globalThis || el === document.documentElement ? 0 : el._id;
        if (!id || scrollable.get(id) === el) port.request('SCROLL ' + id + ' ' + x + ' ' + y, 0);
    }

    function scrollMethods(target, root) {
        target.scroll = target.scrollTo = function (left, top) {
            scrollPage(root ? globalThis : this, false, left, top);
        };
        target.scrollBy = function (left, top) {
            scrollPage(root ? globalThis : this, true, left, top);
        };
    }

    scrollMethods(Element.prototype, false);
    scrollMethods(globalThis, true);
    for (const [name, axis] of [
        ['scrollX', 'x'],
        ['scrollY', 'y'],
        ['pageXOffset', 'x'],
        ['pageYOffset', 'y'],
    ])
        Object.defineProperty(globalThis, name, {
            get: () => viewOffsets[axis],
            enumerable: true,
            configurable: true,
        });

    Object.defineProperty(Document.prototype, 'scrollingElement', {
        get() {
            return this.documentElement;
        },
    });
    for (const [name, axis] of [
        ['scrollLeft', 'x'],
        ['scrollTop', 'y'],
    ]) {
        Object.defineProperty(Element.prototype, name, {
            get() {
                return scrollPosition(this)[axis];
            },
            set(value) {
                scrollPage(
                    this,
                    false,
                    axis === 'x' ? value : undefined,
                    axis === 'y' ? value : undefined
                );
            },
        });
    }

    Element.prototype.scrollIntoView = function (options) {
        const position = elementRect(this);
        if (!position) return;
        const align = options === false ? 'end' : options?.block || 'start';
        let layer = this.parentElement;
        for (let i = 0; layer && scrollable.get(layer._id) !== layer && i < LIMIT.depth; i++)
            layer = layer.parentElement;
        const box = layer ? elementRect(layer) : new DOMRect(0, 0, page.width, page.height);
        if (!box) return;
        let delta = position.top - box.top;
        if (align === 'center') delta += (position.height - box.height) / 2;
        if (align === 'end') delta = position.bottom - box.bottom;
        if (align === 'nearest' && delta >= 0) delta = Math.max(0, position.bottom - box.bottom);
        scrollPage(layer || globalThis, true, undefined, delta);
    };

    function syncScroll(fields) {
        if (!page.scripts) return;
        const x = Number(fields[1]),
            y = Number(fields[2]);
        const rootChanged = viewOffsets.x !== x || viewOffsets.y !== y;
        const previous = viewOffsets.panels;
        const next = new Map();
        for (let i = 3; i + 2 < fields.length; i += 3)
            next.set(Number(fields[i]), { x: Number(fields[i + 1]), y: Number(fields[i + 2]) });
        viewOffsets.x = x;
        viewOffsets.y = y;
        viewOffsets.panels = next;
        if (page.anchoredPopover && rootChanged) dirty();
        if (rootChanged) document.dispatchEvent(new Event('scroll', { bubbles: true }));
        for (const [id, element] of scrollable) {
            const old = previous.get(id) ?? origin;
            const now = next.get(id) ?? origin;
            if (old.x !== now.x || old.y !== now.y) {
                if (page.anchoredPopover) dirty();
                element.dispatchEvent(new Event('scroll'));
            }
        }
    }

    function viewportRect(el, box) {
        let x = box[0],
            y = box[1];
        if (!viewOffsets.x && !viewOffsets.y && !viewOffsets.panels.size)
            return new DOMRect(x, y, box[2], box[3]);
        for (let node = el, i = 0; node && i <= LIMIT.depth; node = node.parentElement, i++) {
            if (node !== el) {
                const offset = viewOffsets.panels.get(node._id);
                if (offset) {
                    x -= offset.x;
                    y -= offset.y;
                }
            }
            if (node._computed?.raw.position === 'fixed' || topLayers.has(node))
                return new DOMRect(x, y, box[2], box[3]);
        }
        return new DOMRect(x - viewOffsets.x, y - viewOffsets.y, box[2], box[3]);
    }
