    const groups = new Set(['thead', 'tbody', 'tfoot']);
    const cells = new Set(['td', 'th']);

    function tableParent(stack, tag, append, budget) {
        const cell = cells.has(tag);
        const row = tag === 'tr';
        if (!cell && !row && !groups.has(tag) && tag !== 'caption') return stack.at(-1);
        for (let i = stack.length - 1; i >= 0; i--) {
            const name = stack[i].localName;
            if (name === 'template') break;
            if (name === 'table' || ((row || cell) && groups.has(name)) || (cell && name === 'tr')) {
                stack.length = i + 1;

                function implicit(type) {
                    if (stack.length >= LIMIT.depth || lastId + 1 >= budget) return;
                    const el = makeElement(type);
                    append(stack.at(-1), el);
                    stack.push(el);
                }

                if ((cell || row) && name === 'table') implicit('tbody');
                if (cell && name !== 'tr') implicit('tr');
                break;
            }
        }
        return stack.at(-1);
    }

    function tableHints(el) {
        const tag = el.localName;
        const cell = cells.has(tag);
        if (!cell && tag !== 'table' && tag !== 'tr' && !groups.has(tag)) return null;
        const hints = [];
        for (const name of ['width', 'height']) {
            const value = el.getAttribute(name)?.trim();
            if (value && /^\d{1,4}(?:\.\d{1,3})?%?$/.test(value) && parseFloat(value) > 0)
                hints.push([name, value.endsWith('%') ? value : value + 'px']);
        }
        const background = el.getAttribute('bgcolor');
        if (background && /^(#[0-9a-f]{3,8}|[a-z]{1,24})$/i.test(background))
            hints.push(['background-color', background]);
        if (tag === 'table') {
            const space = el.getAttribute('cellspacing');
            if (space && /^\d{1,3}$/.test(space)) hints.push(['border-spacing', space + 'px']);
            if (
                el.getAttribute('align')?.toLowerCase() === 'center' ||
                el.parentElement?.localName === 'center'
            ) {
                hints.push(['margin-left', 'auto'], ['margin-right', 'auto']);
            }
        }
        if (cell) {
            let parent = el.parentElement;
            for (let i = 0; i < 3 && parent && parent.localName !== 'table'; i++)
                parent = parent.parentElement;
            const padding = parent?.getAttribute('cellpadding');
            if (padding && /^\d{1,3}$/.test(padding)) hints.push(['padding', padding + 'px']);
            if (el.hasAttribute('nowrap')) hints.push(['white-space', 'nowrap']);
        }
        return hints.length ? hints : null;
    }

    function tableGrid(table, css) {
        const rows = [];
        const captions = [];
        const foot = [];
        let partial = false;
        for (const child of table.childNodes) {
            if (!child._computed) continue;
            const tag = child.localName;
            if (tag === 'caption') captions.push(child);
            else if (tag === 'tr') rows.push(child);
            else if (groups.has(tag)) {
                const output = tag === 'tfoot' ? foot : rows;
                for (const row of child.childNodes) {
                    if (row.localName === 'tr' && row._computed) output.push(row);
                }
            } else if (tag !== 'colgroup' && tag !== 'col') return null;
        }
        rows.push(...foot);
        if (!rows.length) return null;
        const items = [];
        const free = new Uint16Array(32);
        const sizes = new Uint16Array(32);
        const percents = new Float32Array(32);
        let width = 0;
        let groupEnd = 0;
        const offset = captions.length;
        for (let r = 0; r < rows.length; r++) {
            if (r + offset >= LIMIT.boxes) {
                partial = true;
                break;
            }
            const row = rows[r];
            if (row._computed.raw.display !== 'table-row') return null;
            if (r >= groupEnd) {
                groupEnd = r + 1;
                while (groupEnd < rows.length && rows[groupEnd].parentElement === row.parentElement)
                    ++groupEnd;
            }
            const y = r + 1 + offset;
            let col = 0;
            const start = items.length;
            for (const cell of row.childNodes) {
                const style = cell._computed;
                if (!style) continue;
                if (!cells.has(cell.localName) || style.raw.display !== 'table-cell') return null;
                if (items.length >= LIMIT.boxes) {
                    partial = true;
                    break;
                }
                const across = Number.parseInt(cell.getAttribute('colspan'), 10) || 1;
                const down = Number.parseInt(cell.getAttribute('rowspan'), 10);
                const span = clamp(across, 1, 32);
                const rest = groupEnd - r;
                const height = Math.min(rest, down === 0 ? rest : Math.max(1, down || 1), 32);
                if (across > 32 || ((down === 0 || down > 32) && rest > 32)) partial = true;
                while (col + span <= 32) {
                    let end = col;
                    while (end < col + span && free[end] <= r) ++end;
                    if (end === col + span) break;
                    col = end + 1;
                }
                if (col + span > 32) {
                    partial = true;
                    break;
                }
                free.fill(r + height, col, col + span);
                const background =
                    row._computed.background ||
                    (row.parentElement !== table && row.parentElement?._computed?.background);
                const relative = span === 1 && /^\d*\.?\d+%$/.test(style.raw.width);
                if (relative)
                    percents[col] = Math.max(percents[col], Math.min(100, parseFloat(style.raw.width)));
                items.push({
                    el: cell,
                    column: [col + 1, span],
                    row: [y, height],
                    background,
                    relative,
                });
                if (span === 1) {
                    let content = 0;
                    walk(cell, n => {
                        if (n.nodeType === 3) content += Math.min(n.data.trim().length, 256);
                        if (n.localName === 'img' || n.localName === 'svg') content += 3;
                        if (n.localName === 'input' && n._computed) content += 24;
                        if (content >= 256) return false;
                    });
                    sizes[col] = Math.min(256, Math.max(sizes[col], content));
                }
                col += span;
                width = Math.max(width, col);
            }
            if (start === items.length && row._computed.raw.height)
                items.push({ el: row, column: [1, 1], row: [y, 1] });
        }
        if (!width) return null;
        const best = Math.max(...sizes);
        let total = 0,
            flex = 0;
        for (let i = 0; i < width; i++) {
            total += percents[i];
            if (!percents[i]) flex += sizes[i] || 1;
        }
        const columns = Array.from({ length: width }, (_, i) => {
            if (percents[i]) return { fr: percents[i] };
            if (total > 0 && total < 100 && flex)
                return { fr: ((100 - total) * (sizes[i] || 1)) / flex };
            return !total && sizes[i] && sizes[i] * 4 >= best ? { fr: (sizes[i] * 100) / best } : {};
        });
        const c = table._computed;
        const space = c.raw['border-collapse'] === 'collapse' ? '0' : c.raw['border-spacing'] || '2px';
        const [x, y = x] = space.trim().split(/\s+/);
        const gap = [layoutUnit(y, c.font) ?? 0, layoutUnit(x, c.font) ?? 0];
        if (captions.length)
            items.unshift(...captions.map((el, i) => ({ el, row: [i + 1, 1], column: [1, width] })));
        return { css: { ...css, display: 'grid', columns, gap, align: 'stretch' }, items, partial };
    }
