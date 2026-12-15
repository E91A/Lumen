    const named = {
        black: 0x000000,
        white: 0xffffff,
        silver: 0xc0c0c0,
        gray: 0x808080,
        grey: 0x808080,
        red: 0xff0000,
        green: 0x008000,
        lime: 0x00ff00,
        blue: 0x0000ff,
        yellow: 0xffff00,
        navy: 0x000080,
        teal: 0x008080,
        aqua: 0x00ffff,
        cyan: 0x00ffff,
        magenta: 0xff00ff,
        fuchsia: 0xff00ff,
        purple: 0x800080,
        maroon: 0x800000,
        olive: 0x808000,
        orange: 0xffa500,
        pink: 0xffc0cb,
        brown: 0xa52a2a,
        coral: 0xff7f50,
        gold: 0xffd700,
        dodgerblue: 0x1e90ff,
        tomato: 0xff6347,
        royalblue: 0x4169e1,
        rebeccapurple: 0x663399,
        whitesmoke: 0xf5f5f5,
        lightgray: 0xd3d3d3,
        lightgrey: 0xd3d3d3,
        darkgray: 0xa9a9a9,
        darkgrey: 0xa9a9a9,
        midnightblue: 0x191970,
        slategrey: 0x708090,
        slategray: 0x708090,
        steelblue: 0x4682b4,
        lightblue: 0xadd8e6,
        darkblue: 0x00008b,
        darkgreen: 0x006400,
        crimson: 0xdc143c,
    };
    const rgba = (r, g, b, a = 1) =>
        ((Math.round(clamp(a, 0, 1) * 255) << 24) |
            (Math.round(clamp(r, 0, 255)) << 16) |
            (Math.round(clamp(g, 0, 255)) << 8) |
            Math.round(clamp(b, 0, 255))) >>>
        0;

    function color(value, fallback = 0) {
        const s = String(value || '')
            .trim()
            .toLowerCase();
        if (s === 'transparent') return 0;
        if (Object.hasOwn(named, s)) return (named[s] | 0xff000000) >>> 0;
        if (/^#[0-9a-f]{3,8}$/.test(s)) {
            let code = s.slice(1);
            if (code.length === 3 || code.length === 4) code = [...code].map(c => c + c).join('');
            if (code.length === 6) return (parseInt(code, 16) | 0xff000000) >>> 0;
            if (code.length === 8) return parseInt(code.slice(-2) + code.slice(0, 6), 16);
        }
        const match = /^(rgb|hsl)a?\(([^)]*)\)$/.exec(s);
        if (!match) return fallback;
        const values = match[2].trim().split(/[,\/\s]+/);
        const point = (s, max) => (s?.endsWith('%') ? (parseFloat(s) * max) / 100 : parseFloat(s));
        const a = values.length >= 4 ? point(values[3], 1) : 1;
        if (match[1] === 'rgb') return rgba(...values.slice(0, 3).map(v => point(v, 255)), a);
        const h = ((parseFloat(values[0]) % 360) + 360) % 360;
        const sat = clamp(point(values[1], 1), 0, 1),
            l = clamp(point(values[2], 1), 0, 1);
        const channel = n => {
            const k = (n + h / 30) % 12;
            return 255 * (l - sat * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)));
        };
        return rgba(channel(0), channel(8), channel(4), a);
    }

    function resolveVars(value, vars) {
        const input = String(value);
        if (!input.includes('var(')) return input;
        const state = { vars, seen: new Set(), remaining: 64 };
        return resolveTokens(input, state, 0) ?? '';
    }

    function resolveTokens(text, state, depth) {
        if (depth > 12 || text.length > 4096 || --state.remaining < 0) return null;
        let at = 0,
            result = '';
        while (at < text.length) {
            const open = text.indexOf('var(', at);
            if (open < 0) break;
            let end = open + 4,
                level = 1,
                comma = -1;
            for (; end < text.length && level; end++) {
                const ch = text[end];
                if (ch === '(') level++;
                else if (ch === ')') level--;
                else if (ch === ',' && level === 1 && comma < 0) comma = end;
            }
            if (level !== 0) return null;
            const name = text.slice(open + 4, comma < 0 ? end - 1 : comma).trim();
            if (!/^--[-\w]+$/.test(name)) return null;
            let token = null;
            if (state.vars[name] != null && !state.seen.has(name)) {
                const value = String(state.vars[name]);
                if (!value.includes('var(')) token = value;
                else {
                    state.seen.add(name);
                    token = resolveTokens(value, state, depth + 1);
                    state.seen.delete(name);
                }
            }
            if (token == null && comma >= 0)
                token = resolveTokens(text.slice(comma + 1, end - 1).trim(), state, depth + 1);
            if (token == null) return null;
            result += text.slice(at, open) + token;
            if (result.length > 4096) return null;
            at = end;
        }
        return result.length + text.length - at <= 4096 ? result + text.slice(at) : null;
    }

    function unit(value, fontSize, base, rootFont = page.rootFont || 16) {
        if (value == null || value === 'auto' || value === 'none') return null;
        if (typeof value === 'number') return value;
        const v = String(value).trim().toLowerCase();
        if (/^(?:calc|min|max|clamp)\(/.test(v))
            return expression(v, fontSize, base ?? page.width, false, rootFont);
        const match =
            /^(-?(?:\d+(?:\.\d*)?|\.\d+))(px|pt|pc|in|cm|mm|q|em|rem|ch|ex|[lsd]?vw|[lsd]?vh|vmin|vmax|%)?$/.exec(
                v
            );
        if (!match) return null;
        const n = Number(match[1]);
        if (match[2] === '%') return base == null ? v : (base * n) / 100;
        const scale = {
            em: fontSize,
            rem: rootFont,
            pt: 4 / 3,
            pc: 16,
            in: 96,
            cm: 96 / 2.54,
            mm: 96 / 25.4,
            q: 96 / 101.6,
            ch: fontSize * 0.55,
            ex: fontSize * 0.5,
            vw: page.width / 100,
            dvw: page.width / 100,
            svw: page.width / 100,
            lvw: page.width / 100,
            vh: page.height / 100,
            dvh: page.height / 100,
            svh: page.height / 100,
            lvh: page.height / 100,
            vmin: Math.min(page.width, page.height) / 100,
            vmax: Math.max(page.width, page.height) / 100,
        };
        return clamp(n * (scale[match[2]] ?? 1), -8192, 8192);
    }

    function px(value, font = 16, base = font) {
        return unit(value, font, base) ?? 0;
    }

    function fontId(css, font) {
        if (/(monospace|mono|courier|consolas)/i.test(css['font-family'])) return font <= 13 ? 14 : 13;
        const weight = css['font-weight'];
        const bold = /^(bold|bolder)$/.test(weight) || Number(weight) >= 580;
        if (font < 12) return 0;
        if (font < 13) return bold ? 2 : 1;
        if (font < 14) return bold ? 4 : 3;
        if (font < 15) return bold ? 6 : 5;
        if (font < 16 && !bold) return 7;
        if (font < 17 && !bold) return 15;
        if (font < 18 && bold) return 8;
        if (font < 21) return bold ? 9 : 16;
        if (font < 26) return 10;
        if (font < 33) return 11;
        return 12;
    }

    function tracks(value, font) {
        const result = [];

        function add(s, nesting) {
            if (nesting > 3 || result.length >= 32) return;
            for (const part of splitOutside(s, /\s/)) {
                if (part.startsWith('[') && part.endsWith(']')) {
                    const lines = (result.lines ??= new Map());
                    for (const name of part.slice(1, -1).trim().split(/\s+/)) {
                        if (name && !lines.has(name) && lines.size < 96)
                            lines.set(name, result.length + 1);
                    }
                    continue;
                }
                if (result.length >= 32) return;
                const repeat = /^repeat\((.*)\)$/.exec(part);
                if (repeat) {
                    const [times, list] = splitOutside(repeat[1], /,/);
                    if (!list) continue;
                    if (/^auto-(fill|fit)$/.test(times)) {
                        if (nesting || result.some(t => t.repeat)) continue;
                        const start = result.length;
                        add(list, nesting + 1);
                        if (start < result.length)
                            result[start].repeat = {
                                fit: times === 'auto-fit',
                                count: result.length - start,
                            };
                    } else if (/^\d+$/.test(times)) {
                        const count = clamp(Number(times), 1, 24);
                        for (let i = 0; i < count; i++) add(list, nesting + 1);
                    }
                    continue;
                }
                const range = /^minmax\((.*)\)$/.exec(part);
                const [a, b] = range ? splitOutside(range[1], /,/) : [part, part];
                const min = layoutUnit(a, font);
                if (b?.endsWith('fr')) result.push({ min, fr: clamp(parseFloat(b), 0, 100) });
                else result.push({ min, max: layoutUnit(b, font) });
            }
        }

        if (value && value !== 'none') add(value.replace(/\[/g, ' [').replace(/\]/g, '] '), 0);
        return result;
    }
