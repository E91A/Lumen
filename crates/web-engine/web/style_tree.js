    function closedDetails(e) {
        return e.localName === 'details' && !e.open;
    }

    function sameStyle(previous, next) {
        if (previous === next) return true;
        if (
            !previous ||
            !next ||
            previous.imageBase !== next.imageBase ||
            previous.maskBase !== next.maskBase
        )
            return false;
        const a = previous.raw,
            b = next.raw;

        function different(k) {
            return a[k] !== b[k] && !/^(?:outline(?:-.*)?|transition(?:-.*)?|cursor)$/.test(k);
        }

        for (const k in a) if (different(k)) return false;
        for (const k in b) if (!(k in a) && different(k)) return false;
        return true;
    }

    let pendingStyles = null;
    let lastStyles = null;

    function releaseStyles(focused) {
        const path = new Set();
        for (let e = focused; e && e._computed && path.size <= LIMIT.depth; e = flatParent(e)) {
            if (path.has(e)) break;
            path.add(e);
        }
        walkTree(document, e => {
            if (e.nodeType === 1 && e._computed && !path.has(e)) e._computed = undefined;
        });
    }

    function startStyleTree() {
        const stack = [];
        const rebuild = page.stylesDirty;
        const retain = page.scripts && !page.local && lastId > 512 && !page.compactStyles;
        const computed = new WeakMap();
        computed.previous = retain ? lastStyles : null;
        if (lastId > 128) computed.memo = { tables: new Map(), ids: new WeakMap(), count: 0 };
        let visited = 0;
        let blocks = 0;
        const bounded = !page.scripts && !page.local && lastId > LIMIT.boxes;

        function enter(e, parent, full, inFlow = true) {
            if (!full && !e._reactive) return;
            if (
                stack.length > LIMIT.depth ||
                invisible.has(e.localName) ||
                (e.localName === 'video' && !e.hasAttribute('poster')) ||
                e.hidden ||
                (e.localName === 'dialog' && !e.open && !openPopovers.has(e)) ||
                hiddenPopover(e) ||
                (e.localName === 'noscript' && page.scripts) ||
                (e.localName === 'input' && e.type.toLowerCase() === 'hidden')
            ) {
                delete e._computed;
                return;
            }

            if (bounded && inFlow && blocks > LIMIT.boxes) {
                page.boxLimit = true;
                delete e._computed;
                return;
            }
            full =
                full ||
                (e._sensitive === 2 && changes.size > 0) ||
                (e._sensitive === 1 && changes.has(e)) ||
                (animationChanges.size && animationChanges.has(e));
            if (full && lastId > 1024 && ++visited % 768 === 0) port.collect();
            const c = full ? compute(e, parent, computed) : e._computed;
            const hidden =
                !c || c.raw.display === 'none' || (c.raw.position === 'fixed' && outsideViewport(e, c));
            if ((page.moveLink || page.hoverOnly) && !sameStyle(e._computed, hidden ? undefined : c)) {
                page.moveLink = null;
                page.hoverOnly = false;
            }
            const descend = rebuild || c !== e._computed;
            e._reactive = !!e._sensitive;
            if (hidden) {
                delete e._computed;
                return;
            }
            e._computed = c;
            if (imageElement(e)) updateImage(e);
            let childFlow = inFlow;
            if (bounded && inFlow) {
                if (
                    c.raw.display !== 'inline' &&
                    c.raw.display !== 'inline-block' &&
                    c.raw.display !== 'contents'
                )
                    blocks++;
                if (
                    interactive.has(e.localName) ||
                    e.localName === 'table' ||
                    e.localName === 'svg' ||
                    imageElement(e)
                )
                    childFlow = false;
            }
            stack.push({
                element: e,
                style: c,
                full: descend,
                childFlow,
                collapsed: closedDetails(e),
                summary: false,
                children:
                    e.localName === 'select' || e.localName === 'video' || e.localName === 'canvas'
                        ? null
                        : flatChildren(e),
                index: 0,
            });
        }

        if (rebuild) page.boxLimit = false;
        page.statesDirty = false;
        page.stylesDirty = false;
        if (rebuild || document.documentElement._sensitive) page.rootFont = 16;
        if (rebuild || document.documentElement._reactive) {
            if (rebuild) {
                page.moveLink = null;
                page.hoverOnly = false;
            }
            enter(document.documentElement, null, rebuild);
        }

        let steps = 0;

        function resume() {
            const start = steps;
            while (stack.length) {
                const state = stack[stack.length - 1];
                const { element, children } = state;
                if (!children || state.index >= children.length) {
                    if (element.localName === 'svg') updateVector(element);
                    stack.pop();
                    if (element._reactive && stack.length)
                        stack[stack.length - 1].element._reactive = true;
                    continue;
                }
                if (steps !== start && steps % 32 === 0 && pauseFrame(turnLimit.styleSlice, true))
                    return false;
                if (++steps > nodeLimit() * 2)
                    throw new RangeError('The document exceeds its style budget');
                const child = children[state.index++];
                if (child.nodeType !== 1) continue;
                if (state.collapsed) {
                    if (state.summary || child.localName !== 'summary') {
                        delete child._computed;
                        continue;
                    }
                    state.summary = true;
                }
                enter(child, state.style, state.full, state.childFlow);
                if (child._reactive) element._reactive = true;
            }
            changes.clear();
            animationChanges.clear();
            computed.previous = null;
            computed.memo = null;
            if (rebuild) lastStyles = retain && !page.stylesDirty ? computed : null;
            return true;
        }

        return { version: page.version, resume };
    }

    function discardStaleStyles() {
        if (!pendingStyles) return;
        if (pendingStyles.version === page.version && !page.stylesDirty && !page.statesDirty) return;
        pendingStyles = null;
        page.stylesDirty = true;
    }

    function updateStyleTree() {
        if (!pendingStyles && !page.stylesDirty && !page.statesDirty) return true;
        pendingStyles ??= startStyleTree();
        if (!pendingStyles.resume()) return false;
        pendingStyles = null;
        return page.stylesDirty || page.statesDirty || !pauseFrame(turnLimit.styleSlice, true);
    }
