    const interactiveRoles = new Set([
        'button',
        'link',
        'switch',
        'checkbox',
        'radio',
        'tab',
        'combobox',
        'option',
        'menuitem',
        'menuitemcheckbox',
        'menuitemradio',
        'treeitem',
    ]);

    function target(e) {
        if (picker && e !== picker.owner) return {};
        if (!insideModal(e) || concealed(e._computed)) return {};
        if (e.disabled || e._computed?.raw['pointer-events'] === 'none') return {};
        if (e.localName === 'a' && !(e instanceof SVGElement) && e.hasAttribute('href')) {
            const url = e.href;
            if (!url) return {};
            nodes.set(e._id, e);
            return { node: e._id, url: localFragment(url) === null ? url : undefined };
        }
        if (
            interactive.has(e.localName) ||
            (e.localName === 'label' && (e.hasAttribute('for') || labeledControl(e))) ||
            listens(e) ||
            e.hasAttribute('tabindex') ||
            interactiveRoles.has(e.getAttribute('role'))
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

        const raw = text || el.placeholder || ' ';
        const value = raw
            .slice(0, boundary(raw, 4096))
            .replace(/[\x00-\x09\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069\ud800-\udfff]/gu, c =>
                c.charCodeAt(0) >= 0xd800 ? '\ufffd' : ' '
            );
        box.runs = [{ text: value, color: text ? c.ink : 0xff79838d, font: c.fontIndex }];
        return box;
    }

    function createScene() {
        let remaining = LIMIT.text;
        let password = false;
        let partial = !!page.incomplete;
        let anchor;
        const destination = page.destination;
        page.destination = null;
        const move = page.moveLink;
        page.moveLink = null;
        let drawn;
        const batch = [];
        let count = 0;
        let full = false;
        const sources = popoverSources();
        page.anchoredPopover = false;
        updateLayers();
        const menu = page.menu?.root;
        const foreground = foregroundPath();
        const limit = foreground.length ? Math.min(LIMIT.boxes, 960) : LIMIT.boxes;
        const capacity = limit - (picker ? 13 : 0) - (menu ? 128 : 0);
        if (menu) remaining -= 4096;

        function markHits() {
            if (!drawn) return;
            for (const box of batch) {
                if (box.node) drawn[box.node] = 1;
                if (box.runs) for (const run of box.runs) if (run.node) drawn[run.node] = 1;
            }
        }

        function transfer() {
            port.stage(24);
            const json = stringify(batch);
            port.stage(25);
            const result = port.draw(json, true);
            if (result === null) {
                count -= batch.length;
                partial = full = true;
            } else if (!result) {
                throw new RangeError('Invalid layout batch');
            } else markHits();
            port.stage(21);
            batch.length = 0;
        }

        function enqueue(box) {
            if (batch.length === 32) transfer();
            if (full) return -1;
            batch.push(box);
            return count++;
        }

        partial ||= !!page.boxLimit;
        let deferOverlays = lastId > limit && !page.modal && !menu && !topLayers.size;
        let deferred;
        let boxBudget = capacity;
        if (foreground.length) {
            boxBudget -= 256;
            remaining -= 12288;
        }

        function prioritize(el) {
            if (boxBudget >= capacity) return;
            if (el === foreground[0]) {
                boxBudget = capacity;
                remaining += 12288;
            } else if (count >= boxBudget && foreground.includes(el)) {
                boxBudget++;
            }
        }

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
            for (let i = 0; i < runs.length; ++i) {
                const text = runs[i].text;
                let end = 0;
                if (/^[\x00-\x7f]*$/.test(text)) {
                    end = Math.min(remaining, text.length);
                    remaining -= end;
                } else {
                    while (end < text.length) {
                        const cp = text.codePointAt(end);
                        const size = cp < 128 ? 1 : cp < 2048 ? 2 : cp < 65536 ? 3 : 4;
                        if (remaining < size) break;
                        remaining -= size;
                        end += size === 4 ? 2 : 1;
                    }
                }
                if (end < text.length) {
                    if (end) runs[i].text = text.slice(0, end);
                    runs.length = end ? i + 1 : i;
                    remaining = 0;
                    partial = true;
                    break;
                }
            }
            return runs;
        }

        function inline(e) {
            if (e.nodeType === 3) return true;
            const c = e._computed;
            if (
                e.localName === 'canvas' ||
                pictureNodes.get(e)?.picture ||
                c?.raw['background-image']?.includes('url(')
            )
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
                        !imageElement(e) &&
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
            if (full || (!layer && (el === menu || topLayers.has(el)))) return;
            prioritize(el);
            if (
                count >= boxBudget ||
                depth > LIMIT.depth ||
                (remaining <= 0 && !foreground.includes(el))
            ) {
                partial = true;
                return;
            }
            const c = el._computed;
            if (!c) return;
            if (deferOverlays && !cell && el !== document.body && concealedOverlay(el, c)) {
                deferred ??= [];
                if (deferred.length < capacity) deferred.push({ el, parent, depth, parentGrid });
                else partial = true;
                return;
            }
            const graphic = imageElement(el) || el.localName === 'svg' || el.localName === 'canvas';
            const css = graphic ? boxCSS(c) : (c.geometry ??= boxCSS(c));
            const table =
                el.localName === 'table' && ['table', 'inline-table'].includes(c.raw.display)
                    ? tableGrid(el, css)
                    : null;
            const box = { parent, css: table?.css ?? css, ...lineProps(c), ...target(el) };
            const stack = el === menu && page.modal ? topLayerLevel - 1 : stackLevel(el, c, css);
            if (stack !== undefined) box.stack = stack;
            if (
                layer &&
                el !== menu &&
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
            if (concealed(c)) box.concealed = true;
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
            if (c.shadows) box.shadows = c.shadows;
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
            if (full) return;
            if (sources?.has(el)) sources.set(el, index);
            if (destination && el.contains(destination)) anchor = index;
            if (box.textures && c.raw['text-indent'] && px(c.raw['text-indent'], c.font) <= -1000)
                return;
            if (
                (graphic && box.picture) ||
                el.localName === 'video' ||
                el.localName === 'svg' ||
                el.localName === 'canvas'
            )
                return;
            if (table) {
                partial ||= table.partial;
                for (const item of table.items) add(item.el, index, depth + 1, item);
                return;
            }
            if (editable(el)) {
                if (focusTarget === el && box.node && remaining >= 12288) page.retained = el;
                fieldNode(el, box);
                box.runs = truncate(box.runs);
                return;
            }
            let container = /flex|grid/.test(c.raw.display);
            const control = interactive.has(el.localName);
            const composite =
                el.localName === 'button' &&
                flatChildren(el).some(child => child.nodeType === 1 && (container || !inline(child)));
            if (
                (control && !composite) ||
                (!container && !closedDetails(el) && flatChildren(el).every(inline))
            ) {
                if (control) box.middle = true;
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
                if (child === menu || topLayers.has(child)) continue;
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
        if (lastId > 2048) port.collect();
        const html = document.documentElement._computed,
            body = document.body._computed;
        const root = page.scripts
            ? { parent: 0, element: document.documentElement._id }
            : { parent: 0 };
        const height = html && unit(html.raw.height, html.font, page.height);
        if (Number.isFinite(height) && height >= 0)
            root.css = { size: [null, Math.min(height, 120000)] };
        if (!concealed(html) && html?.raw['background-image']?.includes('gradient('))
            backgroundGradients(html, root);
        enqueue(root);
        if (html && body) add(document.body, 0, 1);
        if (deferred) {
            deferOverlays = false;
            for (const { el, parent, depth, parentGrid } of deferred) {
                if (count >= boxBudget || !remaining) {
                    partial = true;
                    break;
                }
                add(el, parent, depth, null, false, parentGrid);
            }
        }
        if (menu) {
            boxBudget = capacity + 128;
            remaining += 4096;
            add(menu, 0, 1, null, true);
        }
        for (const el of topLayers) {
            if (!rendered(el)) continue;
            prioritize(el);
            if (count + 1 >= boxBudget) {
                partial = true;
                continue;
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
        paintPicker(enqueue, limit - count);
        if (count > batch.length && batch.length) transfer();
        else markHits();
        if (full) {
            page.retained = null;
            if (anchor >= count) anchor = undefined;
        }
        page.drawn = drawn;
        const label = clean(document.title).replace(/\s+/g, ' ');
        const title = label.slice(0, boundary(label, 32));
        return {
            width: page.width,
            height: page.height,
            title,
            background:
                (!concealed(html) && html?.background) ||
                (!concealed(body) && body?.background) ||
                0xffffffff,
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

    let typingUntil = 0;
    let editDeadline = 0;

    function updateField(el) {
        if (el !== focusTarget || el !== page.retained || !editable(el) || !rendered(el)) return false;
        const edit = fieldNode(el, { node: el._id, line: el._computed.line });
        return port.draw(stringify({ edit }));
    }

    function prioritizeInput() {
        const typed = page.typed;
        page.typed = null;
        const now = port.now();
        if (typed) {
            if (typed.hidden || !updateField(typed)) return false;
            typingUntil = now + 120;
            if (page.edit === typed && !pendingStyles && !page.stylesDirty && !page.statesDirty) {
                page.edit = null;
                page.dirty = false;
                return true;
            }
        }
        if (now >= typingUntil || !page.retained || page.retained !== focusTarget) return false;
        if (!editDeadline) editDeadline = now + 240;
        if (now >= editDeadline) return false;
        paintDeadline = Math.min(editDeadline, typingUntil);
        return true;
    }

    function draw() {
        if (page.dirty && (page.typed || typingUntil) && prioritizeInput()) return;
        if (paintDeadline && page.dirty && port.now() < paintDeadline) return;
        paintDeadline = 0;
        if (!page.dirty) return;
        editDeadline = typingUntil = 0;
        if (pauseFrame(turnLimit.styleStart)) return;
        styleReads = null;
        refreshSheets();
        if (pauseFrame(turnLimit.styleStart)) return;
        discardStaleStyles();
        if (page.scripts && page.stylesDirty) {
            if (!focusTarget?.isConnected) {
                focusTarget = document.body;
                page.keyboard = false;
            }
            if (!page.hovered?.isConnected) page.hovered = null;
            if (!page.modal?.isConnected) page.modal = null;
            if (lastId > 512 || shadowCount) releaseStyles(focusTarget);
        }
        if (page.stylesDirty && lastId > 512) {
            page.compactStyles = port.collect();
            if (page.compactStyles) lastStyles = null;
        }
        page.dirty = false;
        const el = page.edit;
        page.edit = null;
        if (el && !pendingStyles && !page.stylesDirty && !page.statesDirty && updateField(el)) return;
        port.stage(20);
        if (!updateStyleTree()) {
            page.dirty = true;
            port.stage(0);
            return;
        }
        if (page.hoverOnly) {
            page.hoverOnly = false;
            port.stage(0);
            return;
        }
        page.retained = null;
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
        loadThumbnails();
        measurePending = true;
        port.stage(0);
    }
