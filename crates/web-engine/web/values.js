    function resolveVars(value, vars) {
        const input = String(value);
        if (!input.includes('var(')) return input;
        if (input.length <= 128 && input.startsWith('var(')) {
            const simple = /^var\(\s*(--[-\w]+)\s*\)$/.exec(input);
            if (simple) {
                const token = customValue(vars, simple[1]);
                return token != null && token.length <= 4096 ? token : '';
            }
        }
        return resolveTokens(input, vars, { remaining: 64 }, 0) ?? '';
    }

    function resolveProperty(scope, name, text, state, depth) {
        state ??= { remaining: 64 };
        const parent = state.active;
        for (let at = parent; at && at.scope === scope; at = at.parent) {
            if (at.name !== name) continue;
            for (let item = parent; item !== at.parent; item = item.parent) item.invalid = true;
            return null;
        }
        const current = { scope, name, parent, invalid: false };
        state.active = current;
        const value = resolveTokens(text, scope, state, depth + 1);
        state.active = parent;
        return current.invalid ? null : value;
    }

    function resolveTokens(text, vars, state, depth) {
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
            let token = customValue(vars, name, state, depth);
            if (comma >= 0 && (token == null || state.active)) {
                const fallback = text.slice(comma + 1, end - 1).trim();
                if (token == null) token = resolveTokens(fallback, vars, state, depth + 1);
                else if (fallback.includes('var(')) resolveTokens(fallback, vars, state, depth + 1);
            }
            if (token == null || state.remaining < 0) return null;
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
            /^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)(px|pt|pc|in|cm|mm|q|em|rem|ch|ex|[lsd]?vw|[lsd]?vh|vmin|vmax|%)?$/.exec(
                v
            );
        if (!match) return null;
        const n = Number(match[1]);
        if (!Number.isFinite(n)) return null;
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
        if (font < 26) return bold ? 10 : 17;
        if (font < 33) return bold ? 11 : 18;
        if (font < 42) return !bold && font < 35 ? 18 : 12;
        return font < 54 ? 19 : 20;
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
                    const [times, list] = splitOutside(repeat[1], ',');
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
                const [a, b] = range ? splitOutside(range[1], ',') : [part, part];
                const min = layoutUnit(a, font);
                if (b?.endsWith('fr')) result.push({ min, fr: clamp(parseFloat(b), 0, 100) });
                else result.push({ min, max: layoutUnit(b, font) });
            }
        }

        if (value && value !== 'none') add(value.replace(/\[/g, ' [').replace(/\]/g, '] '), 0);
        return result;
    }
