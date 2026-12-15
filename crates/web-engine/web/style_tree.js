    function closedDetails(e) {
        return e.localName === 'details' && !e.open;
    }

    function sameStyle(previous, next) {
        if (previous === next) return true;
        if (!previous || !next || previous.imageBase !== next.imageBase) return false;
        const a = previous.raw,
            b = next.raw;

        function different(k) {
            return (
                a[k] !== b[k] && !/^(?:outline(?:-.*)?|box-shadow|transition(?:-.*)?|cursor)$/.test(k)
            );
        }

        for (const k in a) if (different(k)) return false;
        for (const k in b) if (!(k in a) && different(k)) return false;
        return true;
    }

    let pendingStyles = null;

    function startStyleTree() {
        const stack = [];
        const computed = new WeakMap();
        let visited = 0;
        let blocks = 0;
        const bounded = !page.scripts && !page.local && lastId > LIMIT.boxes;

        function enter(e, parent, full, inFlow = true) {
            if (!full && !e._reactive) return;
            if (
                stack.length > LIMIT.depth ||
                invisible.has(e.localName) ||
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
            full = full || e._sensitive === 2 || (e._sensitive === 1 && changes.has(e));
            if (full && lastId > 512 && ++visited % (page.scripts ? 240 : 384) === 0) port.collect();
            const c = full ? compute(e, parent, computed) : e._computed;
            const hidden =
                !c ||
                c.raw.display === 'none' ||
                c.raw.visibility === 'hidden' ||
                (c.raw.position === 'fixed' && outsideViewport(e, c));
            if (page.moveLink && !sameStyle(e._computed, hidden ? undefined : c)) page.moveLink = null;
            e._reactive = !!e._sensitive;
            if (hidden) {
                delete e._computed;
                return;
            }
            e._computed = c;
            if (e.localName === 'img') updateImage(e);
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
                    e.localName === 'img'
                )
                    childFlow = false;
            }
            stack.push({
                element: e,
                style: c,
                full,
                childFlow,
                collapsed: closedDetails(e),
                summary: false,
                children: e.localName === 'select' ? null : flatChildren(e),
                index: 0,
            });
        }

        const full = page.scripts || page.stylesDirty;
        if (full) page.boxLimit = false;
        page.statesDirty = false;
        page.stylesDirty = false;
        if (full || document.documentElement._sensitive) page.rootFont = 16;
        if (full || document.documentElement._reactive) {
            if (full) page.moveLink = null;
            enter(document.documentElement, null, full);
        }

        let steps = 0;

        function resume() {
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
                if (++steps > (LIMIT.nodes + LIMIT.textLeaves) * 2)
                    throw new RangeError('The document exceeds its style budget');
                if (steps % 32 === 0 && pauseFrame(turnLimit.styleSlice)) return false;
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
        return page.stylesDirty || page.statesDirty || !pauseFrame(turnLimit.styleSlice);
    }
