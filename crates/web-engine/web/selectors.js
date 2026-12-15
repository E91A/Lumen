    function splitOutside(s, separator) {
        if (!/[\\"'()[\]]/.test(s))
            return s
                .split(separator)
                .map(p => p.trim())
                .filter(Boolean);
        const parts = [];
        let depth = 0,
            quote = '',
            start = 0;
        for (let i = 0; i < s.length; i++) {
            const c = s[i];
            if (c === '\\') {
                i++;
                continue;
            }
            if (quote) {
                if (c === quote) quote = '';
                continue;
            }
            if (c === '"' || c === "'") {
                quote = c;
                continue;
            }
            if (c === '(' || c === '[') depth++;
            else if (c === ')' || c === ']') depth--;
            else if (depth === 0 && separator.test(c)) {
                if (i > start) parts.push(s.slice(start, i).trim());
                start = i + 1;
            }
        }
        if (depth || quote) return [];
        const last = s.slice(start).trim();
        if (last) parts.push(last);
        return parts.filter(Boolean);
    }

    function compound(source, depth) {
        const tests = [];
        let weight = 0,
            index = '*';
        const tag = /^[a-z][\w-]*|^\*/i.exec(source);
        if (tag) {
            source = source.slice(tag[0].length);
            if (tag[0] !== '*') {
                const name = tag[0].toLowerCase();
                index = name;
                tests.push(e => e.localName === name);
                weight++;
            }
        }
        while (source && tests.length < 16) {
            const ident = /^([.#])([\w-]+)/.exec(source);
            const attr =
                /^\[\s*([\w:-]+)\s*(?:([~^$*|]?=)\s*(?:"([^"]*)"|'([^']*)'|([^\s\]]+))\s*)?\]/.exec(
                    source
                );
            const pseudo = /^:([a-z-]+)(?:\(([^()]*)\))?/i.exec(source);
            if (ident) {
                const [, type, key] = ident;
                if (type === '#' || index[0] !== '#') index = type + key;
                tests.push(type === '#' ? e => e.id === key : e => e.classList.contains(key));
                weight += type === '#' ? 10000 : 100;
                source = source.slice(ident[0].length);
            } else if (attr) {
                const [, key, op] = attr,
                    match = attr[3] ?? attr[4] ?? attr[5] ?? '';
                tests.push(e => {
                    const value = e.getAttribute(key);
                    if (value == null) return false;
                    switch (op) {
                        case '=':
                            return value === match;
                        case '~=':
                            return value.split(/\s+/).includes(match);
                        case '^=':
                            return value.startsWith(match);
                        case '$=':
                            return value.endsWith(match);
                        case '*=':
                            return value.includes(match);
                        case '|=':
                            return value === match || value.startsWith(match + '-');
                        default:
                            return true;
                    }
                });
                weight += 100;
                source = source.slice(attr[0].length);
            } else if (pseudo) {
                const [, key, arg] = pseudo;
                switch (key) {
                    case 'root':
                        tests.push(e => e === document.documentElement);
                        break;
                    case 'popover-open':
                        tests.push(e => openPopovers.has(e));
                        break;
                    case 'first-child':
                        tests.push(e => e.parentNode?.firstElementChild === e);
                        break;
                    case 'last-child':
                        tests.push(e => e.parentNode?.lastElementChild === e);
                        break;
                    case 'only-child':
                        tests.push(e => e.parentNode?.childElementCount === 1);
                        break;
                    case 'empty':
                        tests.push(e => !e.childNodes.length);
                        break;
                    case 'enabled':
                        tests.push(e => !e.disabled);
                        break;
                    case 'disabled':
                        tests.push(e => e.disabled);
                        break;
                    case 'checked':
                        tests.push(e => e.checked);
                        break;
                    case 'link':
                    case 'any-link':
                        tests.push(e => e.localName === 'a' && e.hasAttribute('href'));
                        break;
                    case 'hover':
                        tests.push(e => page.hovered && e.contains(page.hovered));
                        break;
                    case 'focus':
                    case 'focus-visible':
                        tests.push(e => e === document.activeElement);
                        break;
                    case 'focus-within':
                        tests.push(e => e.contains(document.activeElement));
                        break;
                    case 'nth-child':
                        tests.push(e => {
                            const n = e.parentNode?.children.indexOf(e) + 1;
                            return arg === 'even'
                                ? n % 2 === 0
                                : arg === 'odd'
                                  ? n % 2 === 1
                                  : n === Number(arg);
                        });
                        break;
                    case 'not':
                    case 'is':
                    case 'where': {
                        if (depth > 2 || !arg) return null;
                        const options = selectors(arg, depth + 1);
                        if (!options.length) return null;
                        tests.push(e => matchesAny(e, options) !== (key === 'not'));
                        break;
                    }
                    default:
                        return null;
                }
                if (key !== 'where') weight += 100;
                source = source.slice(pseudo[0].length);
            } else return null;
        }
        if (source.length || (!tag && !tests.length)) return null;
        return { weight, index, ok: e => !!e && tests.every(t => t(e)) };
    }

    function selectors(input, depth = 0) {
        const result = [];
        for (const raw of splitOutside(String(input), /,/).slice(0, 32)) {
            if (raw.length > 384) continue;
            const parts = [];
            let relation = ' ',
                weight = 0,
                valid = true,
                index = '*',
                dynamic = 0;
            const tokens = splitOutside(raw.replace(/([>+~])(?![=])/g, ' $1 '), /\s/);
            for (const token of tokens) {
                if (['>', '+', '~'].includes(token)) {
                    relation = token;
                    continue;
                }

                if (dynamic) dynamic = 2;
                else if (/:(hover|focus|checked)/i.test(token)) dynamic = 1;
                const simple = compound(token, depth);
                if (!simple || parts.length >= 12) {
                    valid = false;
                    break;
                }
                index = simple.index;
                parts.push({ ok: simple.ok, relation });
                relation = ' ';
                weight += simple.weight;
            }
            if (valid && parts.length) result.push({ weight, parts, index, dynamic });
        }
        return result;
    }

    function matches(element, selector) {
        const parts = selector.parts;
        let e = element;
        if (!parts.at(-1).ok(e)) return false;
        for (let i = parts.length - 2; i >= 0; i--) {
            const kind = parts[i + 1].relation;
            const next = n =>
                kind === '+' || kind === '~' ? n.previousElementSibling : n.parentElement;
            e = next(e);
            if (kind === ' ' || kind === '~') while (e && !parts[i].ok(e)) e = next(e);
            if (!e || !parts[i].ok(e)) return false;
        }
        return true;
    }

    const matchesAny = (e, list) => list.some(s => matches(e, s));
