    const corners = ['top-left', 'top-right', 'bottom-right', 'bottom-left'];
    const borderStyles = /^(none|hidden|dotted|dashed|solid|double|groove|ridge|inset|outset)$/i;

    function boxShadows(value, style) {
        if (!value || value === 'none' || value.length > 2048) return;
        const layers = [];
        for (const layer of splitOutside(value, ',').slice(0, 8)) {
            const words = splitOutside(layer, /\s/);
            if (words.includes('inset')) continue;
            const lengths = [];
            let ink = null;
            for (const word of words) {
                const length = unit(word, style.font);
                if (typeof length === 'number' && Number.isFinite(length)) {
                    if (word.includes('%') || (length && /[\d.]$/.test(word))) return;
                    lengths.push(length);
                } else {
                    if (ink !== null) return;
                    ink = color(word, null, style.ink);
                    if (ink === null) return;
                }
            }
            const [x, y, blur = 0, spread = 0] = lengths;
            if (lengths.length < 2 || lengths.length > 4 || blur < 0) return;
            ink ??= style.ink;
            if (!(ink >>> 24) || (!x && !y && !blur && spread <= 0)) continue;
            layers.push({
                color: ink,
                offset: [Math.round(clamp(x, -128, 127)), Math.round(clamp(y, -128, 127))],
                blur: Math.round(Math.min(blur, 48)),
                spread: Math.round(clamp(spread, -32, 32)),
            });
            if (layers.length === 3) break;
        }
        if (layers.length) return layers;
    }

    function borderValues(key, value, rtl) {
        const logicalCorner = /^border-(start|end)-(start|end)-radius$/.exec(key);
        if (logicalCorner) {
            const block = logicalCorner[1] === 'start' ? 'top' : 'bottom';
            const inline = (logicalCorner[2] === 'start') !== rtl ? 'left' : 'right';
            return [['border-' + block + '-' + inline + '-radius', value]];
        }
        const four = /^border-(width|color|style|radius)$/.exec(key);
        if (four) {
            const [a, b = a, c = a, d = b] = splitOutside(value.split('/')[0], /\s/);
            const values = [a, b, c, d];
            return (four[1] === 'radius' ? corners : sides).map((name, i) => [
                'border-' + name + '-' + four[1],
                values[i],
            ]);
        }
        const edges =
            /^border(?:-(left|right|top|bottom|inline|block)(?:-(start|end))?)?(?:-(width|style|color))?$/.exec(
                key
            );
        if (!edges) return [[key, value]];
        let chosen = sides;
        if (edges[1] === 'inline' || edges[1] === 'block') {
            chosen =
                edges[1] === 'block' ? ['top', 'bottom'] : rtl ? ['right', 'left'] : ['left', 'right'];
            if (edges[2]) chosen = [chosen[edges[2] === 'start' ? 0 : 1]];
        } else if (edges[1]) chosen = [edges[1]];
        if (edges[3]) {
            const parts = chosen.length === 2 ? splitOutside(value, /\s/) : [value];
            return chosen.map((side, i) => ['border-' + side + '-' + edges[3], parts[i] || parts[0]]);
        }
        const words = splitOutside(value, /\s/);
        const style = words.find(v => borderStyles.test(v)) || 'none';
        const width = words.find(v => /^(\d|\.|calc\(|thin$|medium$|thick$)/i.test(v)) || 'medium';
        const ink = words.find(v => v !== style && v !== width) || 'currentColor';
        return chosen.flatMap(side => [
            ['border-' + side + '-style', style],
            ['border-' + side + '-width', width],
            ['border-' + side + '-color', ink],
        ]);
    }

    function borderMetrics(style, css) {
        const { raw: r, font, ink } = style;
        if (sides.some(side => r['border-' + side + '-style'])) {
            const widths = sides.map(side => {
                const name = 'border-' + side + '-';
                const line = r[name + 'style'];
                if (!line || line === 'none' || line === 'hidden') return 0;
                const value = r[name + 'width'] || 'medium';
                const width =
                    value === 'thin'
                        ? 1
                        : value === 'medium'
                          ? 3
                          : value === 'thick'
                            ? 5
                            : px(value, font);
                return width > 0 ? Math.round(clamp(width, 1, 32)) : 0;
            });
            if (widths.some(Boolean)) {
                const colors = sides.map(side => color(r['border-' + side + '-color'], ink));
                if (widths.every(v => v === widths[0]) && colors.every(v => v === colors[0])) {
                    css.border = widths[0];
                    style.stroke = colors[0];
                } else {
                    css.edges = widths;
                    style.strokes = colors;
                }
            }
        }
        style.radius = cornerRadius(r, font);
    }

    function cornerRadius(r, font) {
        const value =
            r['border-top-left-radius'] ||
            r['border-top-right-radius'] ||
            r['border-bottom-left-radius'] ||
            r['border-bottom-right-radius'];
        return value ? Math.round(clamp(px(value.split(/\s/)[0], font, 128), 0, 64)) : 0;
    }

    function overflowMode(value) {
        if (value === 'clip') return 3;
        if (value === 'hidden') return 1;
        if (value === 'scroll' || value === 'auto' || value === 'overlay') return 2;
        return 0;
    }

    function offsets(style, css) {
        const { raw: r, font } = style;
        if (r.position) css.position = r.position;
        const x = overflowMode(r['overflow-x']),
            y = overflowMode(r['overflow-y']);
        if (x || y) css.overflow = [x || (y === 3 ? 0 : 2), y || (x === 3 ? 0 : 2)];
        const transform = r.transform;
        const translate = r.translate;
        if ((!transform || transform === 'none') && (!translate || translate === 'none')) return;
        css.containing = true;
        let dx = 0,
            dy = 0;
        if (translate && translate !== 'none') {
            const values = splitOutside(translate, /\s/);
            dx = unit(values[0], font) ?? 0;
            dy = unit(values[1], font) ?? 0;
        } else {
            const match = /^translate(x|y|3d)?\((.*)\)$/i.exec(transform);
            if (!match) return;
            const parts = splitOutside(match[2], ',');
            const kind = match[1]?.toLowerCase();
            dx = kind === 'y' ? 0 : (unit(parts[0], font) ?? 0);
            dy = unit(parts[kind === 'y' ? 0 : 1], font) ?? 0;
        }
        if (dx || dy) css.translate = [dx, dy];
    }

    const topLayerLevel = 2147483647;

    function stackLevel(el, style, css) {
        const raw = style.raw;
        const rank = raw['z-index'];
        if (rank && /^[+-]?\d+$/.test(rank)) {
            const positioned = /^(relative|absolute|fixed|sticky)$/.test(raw.position);
            const parent = el.parentElement?._computed?.raw.display;
            if (positioned || /^(inline-)?(flex|grid)$/.test(parent))
                return clamp(Number(rank), -2147483648, topLayerLevel - 1);
        }
        if (
            css.containing ||
            raw.position === 'fixed' ||
            raw.position === 'sticky' ||
            raw.isolation === 'isolate' ||
            Number(raw.opacity) < 1
        )
            return 0;
    }

    function outsideViewport(el, c) {
        const r = c.raw;
        if (
            (page.scripts && (!page.reduceStyles || lastId <= LIMIT.boxes)) ||
            r.position !== 'fixed' ||
            topLayers.has(el) ||
            (!r.transform && !r.translate)
        )
            return false;
        if (r.transform && r.transform !== 'none' && r.translate && r.translate !== 'none')
            return false;
        if (
            r.transform &&
            r.transform !== 'none' &&
            !/^translate(?:x|y|3d)?\([^()]*\)$/i.test(r.transform)
        )
            return false;
        if ((r.rotate && r.rotate !== 'none') || (r.scale && r.scale !== 'none')) return false;
        const css = (c.geometry ??= boxCSS(c));
        if (!css.translate || !css.inset) return false;

        function beyond(axis, near, far) {
            if (![1, 3].includes(css.overflow?.[axis])) return false;
            const offset = css.translate[axis];
            if (typeof offset !== 'string' || !offset.endsWith('%')) return false;
            const delta = parseFloat(offset);
            const edge = delta <= -100 ? near : delta >= 100 ? far : -1;
            if (edge === -1 || css.inset[edge] !== 0 || css.inset[edge === near ? far : near] != null)
                return false;
            return !css.margin || css.margin[edge] === 0;
        }

        if (!beyond(0, 3, 1) && !beyond(1, 0, 2)) return false;
        for (let parent = el.parentElement; parent; parent = parent.parentElement) {
            const p = parent._computed?.raw;
            if (!p) return false;
            for (const type of [
                'transform',
                'translate',
                'perspective',
                'filter',
                'backdrop-filter',
                'rotate',
                'scale',
                'contain',
            ])
                if (p[type] && !['none', 'normal', 'auto'].includes(p[type])) return false;
        }
        return true;
    }
