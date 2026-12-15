    function popoverSources() {
        if (!openPopovers.size) return null;
        const sources = new Map();
        for (const { source } of openPopovers.values()) {
            if (source?.isConnected) sources.set(source, null);
        }
        return sources;
    }

    function anchorAxis(style, near, far, alignment, length, offset) {
        const raw = style.raw;
        for (const side of [near, far]) {
            const value = raw[side]?.trim().toLowerCase();
            if (!value || !value.includes('anchor(')) continue;
            const call = /^anchor\(\s*(left|right|top|bottom|center)\s*\)$/.exec(value);
            const calc =
                !call &&
                /^calc\(\s*anchor\(\s*(left|right|top|bottom|center)\s*\)\s*([+-])\s*(.+)\)$/.exec(
                    value
                );
            const args = call || calc;
            if (!args) continue;
            const from = [near, 'center', far].indexOf(args[1]);
            if (from < 0) continue;
            const units = calc ? unit(args[3], style.font, length) : 0;
            if (!Number.isFinite(units)) continue;
            const distance = args[2] === '-' ? -units : units;
            const shift = Math.round(offset + (side === far ? -distance : distance));
            if (Math.abs(shift) <= 240000) return { from, to: side === far ? 2 : 0, shift };
        }
        if (raw[alignment] === 'anchor-center') return { from: 1, to: 1, shift: offset };
        return null;
    }

    function popoverPlacement(panel, style, sources) {
        const source = openPopovers.get(panel)?.source;
        const index = sources?.get(source);
        if (index == null || !['absolute', 'fixed'].includes(style.raw.position)) return;
        const anchor = style.raw['position-anchor'];
        if (anchor && anchor !== 'auto') return;
        const offset = viewportRect(source, [0, 0, 0, 0]);
        const x = anchorAxis(style, 'left', 'right', 'justify-self', page.width, offset.x);
        const y = anchorAxis(style, 'top', 'bottom', 'align-self', page.height, offset.y);
        if (!x && !y) return;
        return { source: index, x, y };
    }
