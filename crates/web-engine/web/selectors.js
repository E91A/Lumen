    function escapeIdentifier(value) {
        if (!arguments.length) throw new TypeError('Missing identifier');
        const text = String(value);
        let output = '';
        for (let i = 0; i < text.length; i++) {
            const c = text[i],
                code = text.charCodeAt(i);
            if (code === 0) output += '\uFFFD';
            else if (
                code <= 31 ||
                code === 127 ||
                ((!i || (i === 1 && text[0] === '-')) && code >= 48 && code <= 57)
            )
                output += '\\' + code.toString(16) + ' ';
            else if (text === '-') output += '\\-';
            else if (code >= 128 || /[\w-]/.test(c)) output += c;
            else output += '\\' + c;
        }
        return output;
    }

    function escapeEnd(s, start) {
        let end = start + 1;
        if (!/[0-9a-f]/i.test(s[end] || '')) return end + 1;
        while (end < s.length && end <= start + 6 && /[0-9a-f]/i.test(s[end])) end++;
        if (s[end] === '\r' && s[end + 1] === '\n') end += 2;
        else if (/[\r\t\n\f ]/.test(s[end] || '')) end++;
        return end;
    }

    function identifier(text) {
        let end = 1,
            key = '';
        while (end < text.length) {
            const ch = text[end];
            if (ch === '\\') {
                const next = text[end + 1] || '';
                if (!next || /[\r\n\f]/.test(next)) return null;
                const to = escapeEnd(text, end);
                if (/[0-9a-f]/i.test(next)) {
                    const code = parseInt(text.slice(end + 1, to), 16);
                    key +=
                        !code || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)
                            ? '\uFFFD'
                            : String.fromCodePoint(code);
                } else key += next;
                end = to;
            } else if (ch.charCodeAt(0) >= 128 || /[\w-]/.test(ch)) {
                key += ch;
                end++;
            } else break;
        }
        return end === 1 ? null : [text.slice(0, end), text[0], key];
    }

    function splitOutside(s, separator, combinators = false) {
        const literal = typeof separator === 'string';
        if (!/[\\"'()[\]]/.test(s))
            return s
                .split(combinators ? /([>+~])|\s/ : separator)
                .filter(Boolean)
                .map(p => p.trim())
                .filter(Boolean);
        const parts = [];
        let depth = 0,
            quote = '',
            start = 0;
        for (let i = 0; i < s.length; i++) {
            const c = s[i];
            if (c === '\\') {
                i = escapeEnd(s, i) - 1;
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
            else if (depth === 0 && combinators && (c === '>' || c === '+' || c === '~')) {
                if (i > start) parts.push(s.slice(start, i).trim());
                parts.push(c);
                start = i + 1;
            } else if (depth === 0 && (literal ? c === separator : separator.test(c))) {
                if (i > start) parts.push(s.slice(start, i).trim());
                start = i + 1;
            }
        }
        if (depth || quote) return [];
        const last = s.slice(start).trim();
        if (last) parts.push(last);
        return parts.filter(Boolean);
    }

    const sharedClasses = new Map();

    function classesOf(element) {
        if (page.scripts) return element.classList.names;
        if (element._classNames) return element._classNames;
        const value = element.className;
        const cached = sharedClasses.get(value);
        if (cached) return (element._classNames = cached);
        const names = /[\t\n\f\r ]/.test(value)
            ? Array.from(new Set(value.split(/[\t\n\f\r ]+/).filter(Boolean)))
            : value
              ? [value]
              : [];
        if (sharedClasses.size < 768 && value.length <= 128) sharedClasses.set(value, names);
        element._classNames = names;
        return names;
    }

    function compound(source, depth) {
        const tests = [];
        let weight = 0,
            index = '*',
            alternatives,
            required;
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
            const ident =
                source[0] === '#' || source[0] === '.'
                    ? /[\\\u0080-\uFFFF]/.test(source)
                        ? identifier(source)
                        : /^([.#])([\w-]+)/.exec(source)
                    : null;
            const attr =
                /^\[\s*([\w:-]+)\s*(?:([~^$*|]?=)\s*(?:"([^"]*)"|'([^']*)'|([^\s\]]+))\s*)?\]/.exec(
                    source
                );
            const pseudo = /^:([a-z-]+)(?:\(([^()]*)\))?/i.exec(source);
            if (ident) {
                const [, type, key] = ident;
                if (type === '#' || index[0] !== '#') index = type + key;
                tests.push(type === '#' ? e => e.id === key : e => classesOf(e).includes(key));
                weight += type === '#' ? 10000 : 100;
                source = source.slice(ident[0].length);
            } else if (attr) {
                const [, key, op] = attr,
                    match = attr[3] ?? attr[4] ?? attr[5] ?? '';
                if (index === '*') index = '[' + key.toLowerCase() + ']';
                if (page.reduceStyles && op === '=' && /^data-/i.test(key))
                    (required ??= []).push([key.toLowerCase(), match]);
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
                const key = pseudo[1].toLowerCase(),
                    arg = pseudo[2];
                let score = 100;
                switch (key) {
                    case 'defined':
                        tests.push(isDefined);
                        break;
                    case 'root':
                        index = 'html';
                        tests.push(e => e === nodeDocument(e).documentElement);
                        break;
                    case 'modal':
                        tests.push(e => modalStack.includes(e));
                        break;
                    case 'open':
                        tests.push(e => ['dialog', 'details'].includes(e.localName) && e.open);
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
                        tests.push(
                            e =>
                                !e.childNodes.some(
                                    child =>
                                        child.nodeType === 1 || (child.nodeType === 3 && child.length)
                                )
                        );
                        break;
                    case 'enabled':
                        tests.push(e => canDisable(e) && !controlDisabled(e));
                        break;
                    case 'disabled':
                        tests.push(e => canDisable(e) && controlDisabled(e));
                        break;
                    case 'checked':
                        tests.push(e => (e.localName === 'option' ? e.selected : e.checked));
                        break;
                    case 'link':
                    case 'any-link':
                        if (index === '*') index = 'a';
                        tests.push(e => e.localName === 'a' && e.hasAttribute('href'));
                        break;
                    case 'hover':
                        tests.push(e => page.hovered && e.contains(page.hovered));
                        break;
                    case 'focus':
                    case 'focus-visible':
                        tests.push(e => e === focusInside(treeRoot(e)));
                        break;
                    case 'focus-within':
                        tests.push(e => includesHost(e, focusTarget));
                        break;
                    case 'nth-child':
                        tests.push(e => {
                            if (!e.parentNode) return false;
                            let n = 1;
                            for (const child of e.parentNode.childNodes) {
                                if (child === e) break;
                                if (child.nodeType === 1) n++;
                            }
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
                        score = key === 'where' ? 0 : Math.max(...options.map(option => option.weight));
                        if (key !== 'not' && index === '*') {
                            const keys = new Set(options.map(option => option.index));
                            if (!keys.has('*')) {
                                if (keys.size === 1) index = options[0].index;
                                else if (
                                    keys.size <= 12 &&
                                    (!alternatives || keys.size < alternatives.length)
                                )
                                    alternatives = Array.from(keys);
                            }
                        }
                        tests.push(e => matchesAny(e, options) !== (key === 'not'));
                        break;
                    }
                    default:
                        return null;
                }
                weight += score;
                source = source.slice(pseudo[0].length);
            } else return null;
        }
        if (source.length || (!tag && !tests.length)) return null;
        const ok =
            tests.length === 1
                ? tests[0]
                : e => {
                      for (const test of tests) if (!test(e)) return false;
                      return true;
                  };
        return { weight, index, alternatives: index === '*' ? alternatives : undefined, required, ok };
    }

    function selectors(input, depth = 0, cache = null) {
        const result = [];
        for (const raw of splitOutside(String(input), ',').slice(0, 32)) {
            if (raw.length > 384) continue;
            const parts = [];
            let relation = ' ',
                weight = 0,
                valid = true,
                index = '*',
                dynamic = 0,
                alternatives;
            const tokens = splitOutside(raw, /\s/, true);
            for (const token of tokens) {
                if (['>', '+', '~'].includes(token)) {
                    relation = token;
                    continue;
                }

                if (dynamic) dynamic = 2;
                else if (
                    /:(hover|focus|checked|modal|open|popover-open|disabled|enabled)|\[\s*(checked|disabled|open|value|selected|style)\b/i.test(
                        token
                    )
                )
                    dynamic = 1;
                let simple = cache?.get(token);
                if (simple === undefined) {
                    simple = compound(token, depth);
                    if (cache && cache.size < 768 && token.length <= 128) cache.set(token, simple);
                }
                if (!simple || parts.length >= 12) {
                    valid = false;
                    break;
                }
                index = simple.index;
                alternatives = simple.alternatives;
                const part = { ok: simple.ok, relation, index };
                if (simple.required) part.required = simple.required;
                parts.push(part);
                relation = ' ';
                weight += simple.weight;
            }
            if (valid && parts.length) result.push({ weight, parts, index, dynamic, alternatives });
        }
        return result;
    }

    function matches(element, selector) {
        const parts = selector.parts;
        let e = element;
        if (!e || !parts[parts.length - 1].ok(e)) return false;
        for (let i = parts.length - 2; i >= 0; i--) {
            const kind = parts[i + 1].relation;
            const sibling = kind === '+' || kind === '~';
            const test = parts[i].ok;
            e = sibling ? e.previousElementSibling : e.parentElement;
            if (kind === ' ' || kind === '~') {
                while (e && !test(e)) e = sibling ? e.previousElementSibling : e.parentElement;
                if (!e) return false;
            } else if (!e || !test(e)) return false;
        }
        return true;
    }

    const matchesAny = (e, list) => list.some(s => matches(e, s));
