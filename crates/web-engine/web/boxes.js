    const corners = ['top-left', 'top-right', 'bottom-right', 'bottom-left'];
    const borderStyles = /^(none|hidden|dotted|dashed|solid|double|groove|ridge|inset|outset)$/i;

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
            const parts = splitOutside(match[2], /,/);
            const kind = match[1]?.toLowerCase();
            dx = kind === 'y' ? 0 : (unit(parts[0], font) ?? 0);
            dy = unit(parts[kind === 'y' ? 0 : 1], font) ?? 0;
        }
        if (dx || dy) css.translate = [dx, dy];
    }
