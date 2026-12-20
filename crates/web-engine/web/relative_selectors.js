    function pseudoToken(source) {
        if (source[0] !== ':') return null;
        const token = /^:([a-z-]+)/i.exec(source);
        if (!token || source[token[0].length] !== '(') return token;
        const start = token[0].length + 1;
        let depth = 1,
            quote = '';
        for (let i = start; i < source.length; i++) {
            const ch = source[i];
            if (ch === '\\') i = escapeEnd(source, i) - 1;
            else if (quote) {
                if (ch === quote) quote = '';
            } else if (ch === '"' || ch === "'") quote = ch;
            else if (ch === '(') depth++;
            else if (ch === ')' && --depth === 0)
                return [source.slice(0, i + 1), token[1], source.slice(start, i).trim()];
        }
        return null;
    }

    function nthFormula(input) {
        const formula = input?.trim().toLowerCase();
        if (!formula) return null;
        if (formula === 'odd') return n => (n & 1) === 1;
        if (formula === 'even') return n => (n & 1) === 0;
        if (/^[+-]?\d{1,9}$/.test(formula)) {
            const value = Number(formula);
            return n => n === value;
        }
        const m = /^([+-]?)(\d{0,9})n(?:\s*([+-])\s*(\d{1,9}))?$/.exec(formula);
        if (!m) return null;
        const step = Number(m[1] + (m[2] || '1'));
        const offset = m[4] ? Number(m[3] + m[4]) : 0;
        if (!step) return n => n === offset;
        return n => (n - offset) / step >= 0 && (n - offset) % step === 0;
    }

    function positionTest(key, arg, depth) {
        const typed = key.endsWith('-of-type');
        const reverse = key.includes('last-');
        const only = key.startsWith('only-');
        const nth = key.startsWith('nth-');
        if (nth !== (arg !== undefined)) return null;
        const expression = /^(.+?)\s+of\s+(.+)$/i.exec(arg || '');
        if (expression && (typed || depth > 2)) return null;
        const filters = expression ? selectors(expression[2], depth + 1) : null;
        const allowed = nth ? nthFormula(expression?.[1] ?? arg) : n => n === 1;
        if (!allowed || (filters && !filters.length)) return null;
        const ok = (el, scope) => {
            if (filters && !matchesAny(el, filters, scope)) return false;
            const list = el.parentNode?.childNodes;
            if (!list) return allowed(1);
            let position = 1;
            for (let i = 0; i < list.length; i++) {
                const child = list[reverse ? list.length - i - 1 : i];
                if (child === el) {
                    if (!only) return allowed(position);
                    continue;
                }
                if (child.nodeType !== 1) continue;
                if (typed && (child.localName !== el.localName || child._ns !== el._ns)) continue;
                if (only) return false;
                if (!filters || matchesAny(child, filters, scope)) position++;
            }
            return only;
        };
        return { ok, score: 100 + (filters ? Math.max(...filters.map(f => f.weight)) : 0) };
    }

    function matchesRelative(root, options) {
        let work = 4096;

        function visit(el, parts, index, level) {
            if (level > LIMIT.depth || work <= 0) return false;
            const { relation, ok } = parts[index];
            const sibling = relation === '+' || relation === '~';
            const children = sibling ? el.parentNode?.childNodes : el.childNodes;
            if (!children) return false;
            const begin = sibling ? children.indexOf(el) + 1 : 0;
            for (let i = begin; i < children.length; i++) {
                if (--work < 0) return false;
                const child = children[i];
                if (child.nodeType !== 1) continue;
                if (
                    ok(child, root) &&
                    (index + 1 === parts.length || visit(child, parts, index + 1, level + 1))
                )
                    return true;
                if (relation === '+') return false;
                if (relation === ' ' && visit(child, parts, index, level + 1)) return true;
            }
            return false;
        }

        for (const option of options) if (visit(root, option.parts, 0, 0)) return true;
        return false;
    }

    function matchesChain(element, parts, scope) {
        let work = 1024;

        function left(el, index) {
            const relation = parts[index + 1].relation;
            const ok = parts[index].ok;
            const sibling = relation === '+' || relation === '~';
            const repeat = relation === ' ' || relation === '~';
            const list = sibling && el.parentNode?.childNodes;
            let i = list ? list.indexOf(el) : 0;
            for (;;) {
                if (--work < 0) return false;
                if (sibling) {
                    do {
                        if (--i < 0) return false;
                        el = list[i];
                    } while (el.nodeType !== 1);
                } else {
                    el = el.parentElement;
                    if (!el) return false;
                }
                if (ok(el, scope) && (!index || left(el, index - 1))) return true;
                if (!repeat) return false;
            }
        }

        return left(element, parts.length - 2);
    }
