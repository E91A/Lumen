    const lists = new Set();

    function mediaLength(text, feature) {
        const s = text.trim();
        if (feature === 'resolution') {
            const match = /^(\d+(?:\.\d+)?)(dppx|dpi|dpcm|x)$/.exec(s);
            if (!match) return null;
            return Number(match[1]) * ({ dpi: 1 / 96, dpcm: 2.54 / 96 }[match[2]] ?? 1);
        }
        if (feature === 'aspect-ratio') {
            const m = /^(\d+(?:\.\d+)?)\s*(?:\/\s*(\d+(?:\.\d+)?))?$/.exec(s);
            if (!m || (m[2] && !Number(m[2]))) return null;
            return Number(m[1]) / Number(m[2] || 1);
        }
        if (/^(?:calc|min|max|clamp)\(/.test(s) && !s.includes('%'))
            return expression(s, 16, 0, false, 16, true);
        if (!/^(?:0|(?:\d+(?:\.\d*)?|\.\d+)(?:px|em|rem|pt|vw|vh|dvh|vmin|vmax))$/.test(s)) return null;
        return unit(s, 16, undefined, 16);
    }

    const mediaSizes = () => ({
        width: page.width,
        height: page.height,
        resolution: 1,
        'aspect-ratio': page.width / page.height,
    });

    function compareMedia(a, op, b) {
        if (a == null || b == null) return false;
        switch (op) {
            case '>':
                return a > b;
            case '<':
                return a < b;
            case '>=':
                return a >= b;
            case '<=':
                return a <= b;
            case '=':
                return a === b;
            default:
                return false;
        }
    }

    function mediaFeature(expr, sizes = mediaSizes()) {
        if (expr.includes(':')) {
            const i = expr.indexOf(':');
            const name = expr.slice(0, i).trim(),
                value = expr.slice(i + 1).trim();
            const mode = name.slice(0, 4);
            const feature = mode === 'min-' || mode === 'max-' ? name.slice(4) : name;
            if (Object.hasOwn(sizes, feature)) {
                const op = mode === 'min-' ? '>=' : mode === 'max-' ? '<=' : '=';
                return compareMedia(sizes[feature], op, mediaLength(value, feature));
            }
            if (sizes.resolution === undefined) return false;
            const values = {
                'prefers-color-scheme': page.dark ? 'dark' : 'light',
                'prefers-reduced-motion': 'reduce',
                orientation: page.width >= page.height ? 'landscape' : 'portrait',
                hover: 'hover',
                'any-hover': 'hover',
                pointer: 'fine',
                'any-pointer': 'fine',
                'display-mode': 'browser',
                scripting: page.scripts ? 'enabled' : 'none',
            };
            return Object.hasOwn(values, name) && values[name] === value;
        }
        if (
            sizes.resolution !== undefined &&
            ['hover', 'any-hover', 'pointer', 'any-pointer', 'color'].includes(expr)
        )
            return true;
        if (expr === 'scripting') return page.scripts;
        const parts = expr.split(/\s*(<=|>=|=|<|>)\s*/);
        if (parts.length === 1) return Object.hasOwn(sizes, expr) && sizes[expr] > 0;
        if (parts.length === 3) {
            const [a, op, b] = parts;
            if (Object.hasOwn(sizes, a)) return compareMedia(sizes[a], op, mediaLength(b, a));
            if (Object.hasOwn(sizes, b)) return compareMedia(mediaLength(a, b), op, sizes[b]);
        }
        if (parts.length === 5) {
            const [a, first, name, last, b] = parts;
            if (!Object.hasOwn(sizes, name) || first[0] !== last[0] || first === '=') return false;
            return (
                compareMedia(mediaLength(a, name), first, sizes[name]) &&
                compareMedia(sizes[name], last, mediaLength(b, name))
            );
        }
        return false;
    }

    function mediaMatches(query) {
        return splitOutside(String(query).toLowerCase(), ',').some(q => {
            const negate = q.startsWith('not ');
            const body = negate ? q.slice(4).trim() : q;
            const result = body.split(/\s+and\s+/).every(part => {
                if (/^(only )?(screen|all)$/.test(part)) return true;
                if (!part.startsWith('(') || !part.endsWith(')')) return false;
                return mediaFeature(part.slice(1, -1).trim());
            });
            return negate ? !result : result;
        });
    }

    class MediaQueryList extends EventTarget {
        constructor(query) {
            super();
            this.media = String(query);
            this._last = this.matches;
        }

        get matches() {
            return mediaMatches(this.media);
        }

        addListener(callback) {
            this.addEventListener('change', callback);
        }

        removeListener(callback) {
            this.removeEventListener('change', callback);
        }

        update() {
            const matches = this.matches;
            if (this._last === matches) return;
            this._last = matches;
            this.dispatchEvent(Object.assign(new Event('change'), { matches, media: this.media }));
        }
    }
    define('MediaQueryList', MediaQueryList);
    define('matchMedia', query => {
        const item = new MediaQueryList(query);

        if (lists.size < 64) lists.add(item);
        return item;
    });
