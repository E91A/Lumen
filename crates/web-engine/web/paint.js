    function closedDetails(e) {
        return e.localName === 'details' && !e.open;
    }

    function target(e) {
        if (picker && e !== picker.owner) return {};
        if (page.modal && !page.modal.contains(e)) return {};
        if (e.disabled || e._computed?.raw['pointer-events'] === 'none') return {};
        if (e.localName === 'a' && e.hasAttribute('href')) {
            const url = e.href;
            if (!url) return {};
            nodes.set(e._id, e);
            return { node: e._id, url: localFragment(url) === null ? url : undefined };
        }
        if (
            interactive.has(e.localName) ||
            listens(e) ||
            e.hasAttribute('tabindex') ||
            ['button', 'link', 'switch', 'checkbox', 'radio', 'tab'].includes(e.getAttribute('role'))
        ) {
            nodes.set(e._id, e);
            return { node: e._id };
        }
        return {};
    }

    function fieldNode(el, box) {
        const c = el._computed;
        const current = focusTarget === el;
        const text = el.value;
        const multiline = el.localName === 'textarea';
        const r = current ? range(el) : {};
        box.field = { multiline, placeholder: !text, caret: r.caret, anchor: r.anchor };
        box.preserve = true;
        box.nowrap = !multiline;
        box.middle = !multiline;

        const value = (text || el.placeholder || ' ')
            .slice(0, 4096)
            .replace(/[\x00-\x09\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g, ' ');
        box.runs = [{ text: value, color: text ? c.ink : 0xff79838d, font: c.fontIndex }];
        return box;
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

    function createScene() {
        let remaining = LIMIT.text;
        let password = false;
        let partial = !!page.incomplete;
        let anchor;
        const destination = page.destination;
        page.destination = null;
        let move = page.moveLink;
        page.moveLink = null;
        let drawn;
        const batch = [];
        const computed = new WeakMap();
        let visited = 0;
        let count = 0;
        const sources = popoverSources();
        page.anchoredPopover = false;
        const boxBudget = picker ? LIMIT.boxes - 13 : LIMIT.boxes;
        let blocks = 0;
        const bounded = !page.scripts && !page.local && lastId > LIMIT.boxes;

        function markHits() {
            if (!drawn) return;
            for (const box of batch) {
                if (box.node) drawn[box.node] = 1;
                if (box.runs) for (const run of box.runs) if (run.node) drawn[run.node] = 1;
            }
        }

        function transfer() {
            markHits();
            port.stage(24);
            const json = stringify(batch);
            port.stage(25);
            if (!port.draw(json, true)) throw new RangeError('The document exceeds its layout budget');
            port.stage(21);
            batch.length = 0;
            if (count % 160 === 0) port.collect();
        }

        function enqueue(box) {
            if (batch.length === 20) transfer();
            batch.push(box);
            return count++;
        }

        function visit(e, parent, level, full, inFlow = true) {
            if (!full && !e._reactive) return;
            if (
                level > LIMIT.depth ||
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
            if (move && !sameStyle(e._computed, hidden ? undefined : c)) move = null;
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
            const collapsed = closedDetails(e);
            let summary = false;
            if (e.localName !== 'select')
                for (const child of flatChildren(e)) {
                    if (child.nodeType === 1) {
                        if (collapsed) {
                            if (summary || child.localName !== 'summary') {
                                delete child._computed;
                                continue;
                            }
                            summary = true;
                        }
                        visit(child, c, level + 1, full, childFlow);
                        if (child._reactive) e._reactive = true;
                    }
                }
            if (e.localName === 'svg') updateVector(e);
        }

        if (page.stylesDirty || page.statesDirty) {
            const full = page.scripts || page.stylesDirty;
            if (full) page.boxLimit = false;
            page.statesDirty = false;
            page.stylesDirty = false;
            if (full || document.documentElement._sensitive) page.rootFont = 16;
            if (full || document.documentElement._reactive) {
                if (full) move = null;
                visit(document.documentElement, null, 0, full);
            }
            changes.clear();
        }
        partial ||= !!page.boxLimit;
        page.modal =
            activeDialog() ??
            (page.scripts
                ? document.querySelectorAll('[aria-modal="true"]').filter(rendered).at(-1)
                : null);
        information.visible = needsSummary(document.body);
        if (!information.visible) summaryDeadline = 0;
        if (information.visible) {
            scrollable.clear();
            nodes.clear();
            return summaryScene();
        }
        if (move && move === focusTarget && rendered(move) && port.draw(stringify({ jump: move._id })))
            return null;
        nodes.clear();
        scrollable.clear();
        page.tabStops = null;
        page.keepLinks =
            !page.scripts &&
            !destination &&
            lastId >= 64 &&
            (focusTarget === document.body || focusTarget?.localName === 'a');
        drawn = page.scripts ? null : new Uint8Array(lastId + 1);

        function truncate(runs) {
            const result = [];
            for (const run of runs) {
                if (run.text.length > remaining) {
                    partial = true;
                    if (remaining <= 0) break;
                    run.text = run.text.slice(0, boundary(run.text, remaining));
                }
                remaining -= run.text.length;
                result.push(run);
            }
            return result;
        }

        function inline(e) {
            if (e.nodeType === 3) return true;
            const c = e._computed;
            if (pictureNodes.get(e)?.picture || c?.raw['background-image']?.includes('url('))
                return false;
            return (
                !c ||
                ((c.raw.display === 'inline' ||
                    (c.raw.display === 'inline-block' &&
                        !c.raw.width &&
                        !c.raw.height &&
                        e.localName === 'a' &&
                        !sides.some(side => px(c.raw['margin-' + side], c.font)))) &&
                    c.raw.position !== 'absolute' &&
                    c.raw.position !== 'fixed' &&
                    !interactive.has(e.localName) &&
                    ((c.raw.display === 'inline' &&
                        e.localName !== 'li' &&
                        e.localName !== 'img' &&
                        e.localName !== 'svg') ||
                        (!c.background &&
                            !px(c.raw['padding-left'], c.font) &&
                            !px(c.raw['padding-right'], c.font))) &&
                    !px(c.raw['border-top-width'], c.font) &&
                    !px(c.raw['border-left-width'], c.font) &&
                    (!c.raw.width || c.raw.width === 'auto') &&
                    (!c.raw.height || c.raw.height === 'auto') &&
                    flatChildren(e).every(child => child.nodeType !== 1 || inline(child)))
            );
        }

        function lineProps(c) {
            return {
                line: c.line,
                align: c.raw['text-align'],
                nowrap: ['nowrap', 'pre'].includes(c.raw['white-space']) || undefined,
                preserve: /^pre/.test(c.raw['white-space']) || undefined,
            };
        }

        function add(el, parent, depth, cell = null, layer = false, parentGrid = null) {
            if (!layer && topLayers.has(el)) return;
            if (count >= boxBudget || depth > LIMIT.depth || remaining <= 0) {
                partial = true;
                return;
            }
            const c = el._computed;
            if (!c) return;
            const graphic = el.localName === 'img' || el.localName === 'svg';
            const css = graphic ? boxCSS(c) : (c.geometry ??= boxCSS(c));
            const table =
                el.localName === 'table' && ['table', 'inline-table'].includes(c.raw.display)
                    ? tableGrid(el, css)
                    : null;
            const box = { parent, css: table?.css ?? css, ...lineProps(c), ...target(el) };
            const stack = stackLevel(el, c, css);
            if (stack !== undefined) box.stack = stack;
            if (
                layer &&
                css.position === 'fixed' &&
                css.inset?.every(n => n === 0) &&
                css.margin?.every(n => n == null)
            ) {
                box.css = { ...css, position: 'relative', inset: undefined, margin: undefined };
            }
            if (cell) {
                box.css = { ...box.css, column: cell.column, row: cell.row };
                if (cell.relative && box.css.size) box.css.size = [null, box.css.size[1]];
                if (cell.background) box.background = cell.background;
                if (c.raw['vertical-align'] !== 'top') box.middle = true;
            }
            if (page.scripts || css.overflow) box.element = el._id;
            if (page.scripts && css.overflow?.includes(2)) scrollable.set(el._id, el);
            if (Number(c.raw.opacity) === 0) box.transparent = true;
            if (
                (css.position === 'fixed' || el.getAttribute('role') === 'dialog') &&
                c.raw['pointer-events'] !== 'none'
            )
                box.shield = true;
            if (graphic) imageMetrics(el, box);
            if (el.localName === 'select') selectBox(el, box, c);
            if (
                (c.raw.display === 'inline-block' || (graphic && c.raw.display === 'inline')) &&
                el.parentElement?._computed?.raw['text-align'] === 'center' &&
                css.size?.[0] != null &&
                !/grid|flex/.test(el.parentElement._computed.raw.display)
            ) {
                const m = css.margin || [0, 0, 0, 0];
                if (!m[1] && !m[3]) box.css = { ...css, margin: [m[0], null, m[2], null] };
            }
            if (el.localName === 'input' && el.type.toLowerCase() === 'password') password = true;
            if (!c.raw['mask-image'] || !maskBackground(el, c, box)) {
                if (c.raw['background-image']) backgroundImage(el, c, box);
                if (c.background) box.background = c.background;
            }
            imageFilter(c, box);
            if (css.border) box.stroke = c.stroke;
            if (css.edges) box.strokes = c.strokes;
            if (c.radius) box.radius = c.radius;
            if (page.keyboard && !page.keepLinks && el === focusTarget && !editable(el))
                box.ring = true;
            const grid = /^(?:inline-)?grid$/.test(c.raw.display) ? gridTemplate(c, box.css) : null;
            if (grid?.areas) box.css = { ...box.css, rows: grid.rows, columns: grid.columns };
            if (parentGrid) box.css = gridPosition(c.raw, parentGrid, box.css);
            if (layer && sources) {
                box.placement = popoverPlacement(el, c, sources);
                if (box.placement) page.anchoredPopover = true;
            }
            const index = enqueue(box);
            if (sources?.has(el)) sources.set(el, index);
            if (destination && el.contains(destination)) anchor = index;
            if (box.textures && c.raw['text-indent'] && px(c.raw['text-indent'], c.font) <= -1000)
                return;
            if (graphic && box.picture) return;
            if (table) {
                partial ||= table.partial;
                for (const item of table.items) add(item.el, index, depth + 1, item);
                return;
            }
            if (editable(el)) {
                if (!page.scripts && focusTarget === el && remaining >= 4096) page.retained = el;
                fieldNode(el, box);
                box.runs = truncate(box.runs);
                return;
            }
            let container = /flex|grid/.test(c.raw.display);
            if (
                interactive.has(el.localName) ||
                (!container && !closedDetails(el) && flatChildren(el).every(inline))
            ) {
                if (interactive.has(el.localName)) box.middle = true;
                box.runs = truncate(runsFor(el, c));
                return;
            }
            const row = container ? null : controlRow(el);
            if (row) {
                box.css = { ...box.css, ...row.css };
                container = true;
            }
            let pending = [];

            function flush() {
                if (pending.length && pending.some(run => run.text.trim())) {
                    if (count < boxBudget)
                        enqueue({ parent: index, ...lineProps(c), runs: truncate(pending) });
                    else partial = true;
                }
                pending = [];
            }

            const children = row?.items ?? layoutChildren(el);
            for (let at = 0; at < children.length; at++) {
                const child = children[at];
                if (child === null) {
                    if (count < boxBudget) enqueue({ parent: index, css: { grow: 1, size: [0, 0] } });
                    else partial = true;
                    continue;
                }
                if (topLayers.has(child)) continue;
                if (!container && lineControl(child) && !pending.some(run => run.text.trim())) {
                    const row = controlSequence(children, at, c, !!el._itemSpacing);
                    if (row && count + 2 < boxBudget && depth + 2 <= LIMIT.depth) {
                        pending = [];
                        const group = enqueue({ parent: index, css: row.css });
                        for (let i = at; i <= row.last; i++) {
                            const item = children[i];
                            if (lineControl(item)) add(item, group, depth + 2);
                        }
                        at = row.last;
                        continue;
                    }
                }
                if (child.nodeType === 3 && !closedDetails(el))
                    pending.push(...runsFor(child, flatParent(child)?._computed || c));
                else if (child._computed) {
                    if (!container && inline(child))
                        pending.push(...runsFor(child, child._computed, target(child), true));
                    else {
                        flush();
                        add(child, index, depth + 1, null, false, grid);
                    }
                }
            }
            flush();
        }

        port.stage(21);
        if (lastId > 512) port.collect();
        const html = document.documentElement._computed,
            body = document.body._computed;
        const root = page.scripts
            ? { parent: 0, element: document.documentElement._id }
            : { parent: 0 };
        const height = html && unit(html.raw.height, html.font, page.height);
        if (Number.isFinite(height) && height >= 0)
            root.css = { size: [null, Math.min(height, 120000)] };
        if (html?.raw['background-image']?.includes('gradient(')) backgroundGradients(html, root);
        enqueue(root);
        if (html && body) add(document.body, 0, 1);
        for (const el of topLayers) {
            if (!rendered(el)) continue;
            if (count + 1 >= LIMIT.boxes) {
                partial = true;
                break;
            }
            const modal = modalStack.includes(el);
            const layer = enqueue({
                parent: 0,
                stack: topLayerLevel,
                css: {
                    position: 'fixed',
                    display: 'flex',
                    direction: 'column',
                    align: 'center',
                    justify: 'center',
                    inset: [0, 0, 0, 0],
                },
                background: modal ? 0x40000000 : undefined,
                shield: modal,
            });
            add(el, layer, 1, null, true);
        }
        paintPicker(enqueue, LIMIT.boxes - count);
        if (count > batch.length && batch.length) transfer();
        else markHits();
        page.drawn = drawn;
        let title = clean(document.title).replace(/\s+/g, ' ').slice(0, 32);
        return {
            width: page.width,
            height: page.height,
            title,
            background: html?.background || body?.background || 0xffffffff,
            password,
            partial,
            anchor,
            retain: !!page.retained,
            links: !!page.keepLinks,
            focus: rendered(focusTarget) && focusTarget !== document.body ? focusTarget._id : 0,
            editing:
                (editable(focusTarget) || focusTarget?.localName === 'select') && rendered(focusTarget),
            nodes: batch,
        };
    }

    function draw() {
        if (paintDeadline && page.dirty && port.now() < paintDeadline) return;
        paintDeadline = 0;
        if (!page.dirty) return;
        styleReads = null;
        refreshSheets();
        if (page.scripts && page.stylesDirty) {
            nodes.clear();
            if (!focusTarget?.isConnected) {
                focusTarget = document.body;
                page.keyboard = false;
            }
            if (!page.hovered?.isConnected) page.hovered = null;
            page.modal = null;
            if (lastId > 512 || shadowCount)
                walkTree(document, e => {
                    if (e.nodeType === 1 && e._computed) e._computed = undefined;
                });
        }
        if (page.stylesDirty && lastId > 512) port.collect();
        page.dirty = false;
        const el = page.edit;
        page.edit = null;
        if (
            el &&
            el === focusTarget &&
            !page.scripts &&
            !page.stylesDirty &&
            !page.statesDirty &&
            editable(el) &&
            rendered(el)
        ) {
            const edit = fieldNode(el, { node: el._id, line: el._computed.line });
            if (port.draw(stringify({ edit }))) return;
        }
        page.retained = null;
        port.stage(20);
        const scene = createScene();
        if (!scene) {
            port.stage(0);
            return;
        }
        port.stage(22);
        const json = stringify(scene);
        port.stage(23);
        if (!port.draw(json)) throw new RangeError('The document exceeds its layout budget');
        page.layoutReady = true;
        measurePending = true;
        port.stage(0);
    }
