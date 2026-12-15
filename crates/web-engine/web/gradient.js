    function gradientStops(parts, style) {
        if (parts.length < 2 || parts.length > 8) return null;
        const stops = [];
        for (const text of parts) {
            const [paint, first, second, extra] = splitOutside(text, /\s/);
            const ink = color(paint, -1, style.ink);
            if (ink === -1 || extra) return null;
            if (!first) {
                stops.push([ink, null]);
                continue;
            }
            for (const value of [first, second]) {
                if (!value) continue;
                const length = unit(value, style.font);
                if (length == null || stops.length >= 8) return null;
                stops.push([ink, length]);
            }
        }
        return stops.length <= 8 ? stops : null;
    }

    function linearDirection(words) {
        if (words.length === 1) {
            const angle = hueDegrees(words[0]);
            return Number.isFinite(angle) ? { angle } : null;
        }
        if (words[0] !== 'to' || words.length > 3) return null;
        let x = 0,
            y = 0;
        for (const key of words.slice(1)) {
            if (!x && (key === 'left' || key === 'right')) x = key === 'left' ? -1 : 1;
            else if (!y && (key === 'top' || key === 'bottom')) y = key === 'top' ? -1 : 1;
            else return null;
        }
        if (x && y) return { corner: [x, y] };
        return { angle: x === 1 ? 90 : x === -1 ? 270 : y === 1 ? 180 : 0 };
    }

    function radialGeometry(words, style) {
        const at = words.indexOf('at');
        const before = at === -1 ? words : words.slice(0, at);
        const center = at === -1 ? ['center'] : words.slice(at + 1);
        if (!center.length || center.length > 2) return null;
        const position = backgroundPosition(center, style.font);
        if (position.some(v => v == null)) return null;
        let kind, extent;
        const size = [];
        for (const word of before) {
            if (!kind && (word === 'ellipse' || word === 'circle')) kind = word;
            else if (!extent && /^(?:closest|farthest)-(?:side|corner)$/.test(word)) extent = word;
            else {
                const length = unit(word, style.font);
                if (length == null || parseFloat(length) <= 0 || size.length >= 2) return null;
                size.push(length);
            }
        }
        if (extent && size.length) return null;
        const circle = kind === 'circle' || (!kind && size.length === 1);
        if (
            size.length &&
            (circle ? size.length !== 1 || typeof size[0] !== 'number' : size.length !== 2)
        )
            return null;
        return {
            position,
            size,
            circle,
            near: extent?.startsWith('closest'),
            side: extent?.endsWith('side'),
        };
    }

    function gradientLayer(layer, style) {
        if (layer.length > 2048) return null;
        const match = /^(linear|radial)-gradient\(([\s\S]+)\)$/i.exec(layer);
        if (!match) return null;
        const parts = splitOutside(match[2].toLowerCase(), /,/);
        if (parts.length < 2 || parts.length > 9) return null;
        const first = splitOutside(parts[0], /\s/);
        const leading = color(first[0], -1, style.ink) === -1;
        const header = leading ? first : [];
        if (leading) parts.shift();
        const stops = gradientStops(parts, style);
        if (!stops) return null;
        if (match[1].toLowerCase() === 'linear') {
            const direction = leading ? linearDirection(header) : { angle: 180 };
            return direction ? { ...direction, stops } : null;
        }
        const radial = radialGeometry(header, style);
        return radial ? { radial, stops } : null;
    }

    function backgroundGradients(style, box) {
        if (style.gradients === undefined) {
            const layers = splitOutside(style.raw['background-image'], /,/).slice(0, 8);
            const result = [];
            let over = true;
            for (const layer of layers) {
                if (/^url\(/i.test(layer)) over = false;
                const item = gradientLayer(layer, style);
                if (!item || item.stops.every(([ink]) => ink >>> 24 === 0)) continue;
                item.over = over;
                result.push(item);
                if (result.length >= 3) break;
            }
            style.gradients = result.length ? result : null;
        }
        if (style.gradients) box.gradients = style.gradients;
    }
