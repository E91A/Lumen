    function areaTemplate(value) {
        if (!value || value === 'none' || value.length > 2048) return null;
        const names = new Map();
        let rows = 0,
            columns = 0,
            start = 0;
        for (const row of value.matchAll(/(["'])([^"']*)\1/g)) {
            if (value.slice(start, row.index).trim() || rows === 32) return null;
            start = row.index + row[0].length;
            const cells = row[2].match(/[\w\u0080-\uFFFF-]+|\.+|\S/g);
            if (!cells || cells.length > 32 || (columns && columns !== cells.length)) return null;
            columns = cells.length;
            for (let col = 0; col < columns; col++) {
                const name = cells[col];
                if (name[0] === '.') continue;
                if (!/^[\w\u0080-\uFFFF-]+$/.test(name)) return null;
                let bound = names.get(name);
                if (!bound) {
                    bound = { left: col, right: col, top: rows, bottom: rows, tiles: 0 };
                    names.set(name, bound);
                }
                bound.left = Math.min(bound.left, col);
                bound.right = Math.max(bound.right, col);
                bound.bottom = rows;
                bound.tiles++;
            }
            rows++;
        }
        if (!rows || value.slice(start).trim()) return null;
        for (const [name, b] of names) {
            const width = b.right - b.left + 1,
                height = b.bottom - b.top + 1;
            if (width * height !== b.tiles) return null;
            names.set(name, { column: [b.left + 1, width], row: [b.top + 1, height] });
        }
        return { names, columns, rows };
    }

    function gridAxis(value, axis, grid) {
        const [start, end] = value.split('/').map(s => s.trim());
        const tracks = grid[axis + 's'];
        const count = Math.max(tracks?.length || 0, grid.areas?.[axis + 's'] || 0);
        const line = (key, after) => {
            if (!key) return 0;
            if (/^-?\d+$/.test(key)) {
                const n = Number(key);
                if (!n || Math.abs(n) > 33) return 0;
                return n < 0 && count ? count + n + 2 : n;
            }
            const explicit = tracks?.lines?.get(key);
            if (explicit) return explicit;
            const named = grid.areas?.names.get(key)?.[axis];
            return named ? named[0] + (after ? named[1] : 0) : 0;
        };
        const span = key => {
            const count = /^span\s+(\d+)$/.exec(key)?.[1];
            return count ? clamp(Number(count), 1, 32) : 0;
        };
        const first = line(start, false),
            last = line(end, true);
        const leading = span(start);
        if (leading) return [last > leading ? last - leading : 0, leading];
        const size = span(end);
        if (size) return [first, size];
        if (first && last && first !== last)
            return [Math.min(first, last), Math.min(32, Math.abs(last - first))];
        if (last > 1 && !first) return [last - 1, 1];
        if (first) return [first, (!end && grid.areas?.names.get(start)?.[axis]?.[1]) || 0];
        return null;
    }

    function areaValues(value) {
        const parts = value.split('/').map(s => s.trim());
        if (parts.length > 4 || parts.some(s => !s)) return [];
        const name = s => (/^[-_a-zA-Z\u0080-\uFFFF][\w\u0080-\uFFFF-]*$/.test(s) ? s : 'auto');
        const [r, c = name(r), re = name(r), ce = name(c)] = parts;
        return [
            ['grid-row', r + '/' + re],
            ['grid-column', c + '/' + ce],
        ];
    }

    function gridPosition(raw, grid, css) {
        const column = raw['grid-column'],
            row = raw['grid-row'];
        if (!column && !row) return css;
        const horizontal = column && gridAxis(column, 'column', grid);
        const vertical = row && gridAxis(row, 'row', grid);
        return { ...css, column: horizontal || undefined, row: vertical || undefined };
    }

    function gridTemplate(style, css) {
        const areas = areaTemplate(style.raw['grid-template-areas']);
        const grid = { areas, rows: css.rows, columns: css.columns };
        if (!areas) return grid;
        for (const axis of ['columns', 'rows']) {
            const current = grid[axis] || [];
            if (current.length >= areas[axis] || current.some(t => t.repeat)) continue;
            const list = current.slice();
            if (current.lines) list.lines = current.lines;
            while (list.length < areas[axis]) list.push({});
            grid[axis] = list;
        }
        return grid;
    }

    function layoutChildren(el) {
        const children = flatChildren(el);
        if (!children.some(child => child._computed?.raw.display === 'contents')) return children;
        const items = [];

        function gather(parent, depth) {
            for (const child of flatChildren(parent)) {
                if (
                    child._computed?.raw.display === 'contents' &&
                    !interactive.has(child.localName) &&
                    child.localName !== 'img' &&
                    child.localName !== 'svg' &&
                    depth < LIMIT.depth
                )
                    gather(child, depth + 1);
                else items.push(child);
            }
        }

        gather(el, 0);
        return items;
    }

    const gridFlow = /^(?:(?:row|column)(?:\s+dense)?|dense(?:\s+(?:row|column))?)$/;

    function implicitTracks(raw, font) {
        const flow = raw['grid-auto-flow']?.toLowerCase();
        const value = {};
        if (flow && gridFlow.test(flow)) {
            if (flow.includes('column')) value.column = true;
            if (flow.includes('dense')) value.dense = true;
        }
        for (const axis of ['rows', 'columns']) {
            const spec = raw['grid-auto-' + axis];
            if (spec && spec !== 'auto' && !/repeat\(|[\[\]]/i.test(spec)) {
                const sizes = tracks(spec, font);
                if (sizes.length) value[axis] = sizes;
            }
        }
        if (value.column || value.dense || value.columns || value.rows) return value;
    }
