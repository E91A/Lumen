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

    function namedLine(key, axis, grid) {
        const explicit = grid[axis + 's']?.lines?.get(key);
        if (!grid.areas) return explicit || 0;
        const edge = /^(.+)-(start|end)$/.exec(key);
        const area = edge && grid.areas.names.get(edge[1])?.[axis];
        if (!area) return explicit || 0;
        const implicit = area[0] + (edge[2] === 'end' ? area[1] : 0);
        return explicit ? Math.min(implicit, explicit) : implicit;
    }

    function gridAxis(start, end, axis, grid) {
        if (!start && !end) return null;
        const tracks = grid[axis + 's'];
        const count = Math.max(tracks?.length || 0, grid.areas?.[axis + 's'] || 0);
        const line = (key, after) => {
            if (!key || key === 'auto') return 0;
            if (/^-?\d+$/.test(key)) {
                const n = Number(key);
                if (!n || Math.abs(n) > 33) return 0;
                return n < 0 && count ? count + n + 2 : n;
            }
            if (key.length > 128 || /\s/.test(key)) return 0;
            return (
                namedLine(key + (after ? '-end' : '-start'), axis, grid) || namedLine(key, axis, grid)
            );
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
        return first ? [first, 0] : null;
    }

    function areaValues(key, value) {
        const parts = value.split('/').map(s => s.trim());
        if (parts.length > (key === 'grid-area' ? 4 : 2) || parts.some(s => !s)) return [];
        const name = s => (/^[-_a-zA-Z\u0080-\uFFFF][\w\u0080-\uFFFF-]*$/.test(s) ? s : 'auto');
        if (key !== 'grid-area') {
            const [start, end = name(start)] = parts;
            return [
                [key + '-start', start],
                [key + '-end', end],
            ];
        }
        const [r, c = name(r), re = name(r), ce = name(c)] = parts;
        return [
            ['grid-row-start', r],
            ['grid-row-end', re],
            ['grid-column-start', c],
            ['grid-column-end', ce],
        ];
    }

    function gridPosition(raw, grid, css) {
        const column = gridAxis(raw['grid-column-start'], raw['grid-column-end'], 'column', grid);
        const row = gridAxis(raw['grid-row-start'], raw['grid-row-end'], 'row', grid);
        if (!column && !row) return css;
        return { ...css, column: column || undefined, row: row || undefined };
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
