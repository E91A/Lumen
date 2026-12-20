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

    const scanTokens = Function.call.bind(RegExp.prototype.exec);

    function splitOutside(s, separator, combinators = false) {
        const literal = typeof separator === 'string';
        if (!/[\\"'()[\]]/.test(s)) {
            if (literal && !s.includes(separator)) {
                const value = s.trim();
                return value ? [value] : [];
            }
            return s
                .split(combinators ? /([>+~])|\s/ : separator)
                .filter(Boolean)
                .map(p => p.trim())
                .filter(Boolean);
        }
        const tokens = literal
            ? /[\\"'()[\],;/]/g
            : combinators
              ? /[\\"'()[\]\s>+~]/g
              : /[\\"'()[\]\s]/g;
        const parts = [];
        let depth = 0,
            quote = '',
            start = 0;
        for (let match; (match = scanTokens(tokens, s)); ) {
            const i = match.index;
            const c = match[0];
            if (c === '\\') {
                tokens.lastIndex = escapeEnd(s, i);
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
    const emptyClasses = Object.freeze([]);

    function classesOf(element) {
        if (element._classNames) return element._classNames;
        const value = element.className;
        if (!value) return emptyClasses;
        const cached = sharedClasses.get(value);
        if (cached) return (element._classNames = cached);
        const names = /[\t\n\f\r ]/.test(value)
            ? arrayFrom(new Set(value.split(/[\t\n\f\r ]+/).filter(Boolean)))
            : [value];
        Object.freeze(names);
        if (sharedClasses.size < 768 && value.length <= 128) sharedClasses.set(value, names);
        element._classNames = names;
        return names;
    }

    const universalSelector = () => true;

    function compoundTest(tests) {
        if (!tests.length) return universalSelector;
        if (tests.length === 1) return tests[0];
        if (tests.length === 2) {
            const first = tests[0],
                second = tests[1];
            return (e, scope, memo) => first(e, scope, memo) && second(e, scope, memo);
        }
        return (e, scope, memo) => {
            for (let i = 0; i < tests.length; i++) if (!tests[i](e, scope, memo)) return false;
            return true;
        };
    }

    function alternativesTest(options) {
        if (!options.every(option => option.parts.length === 1))
            return (e, scope, memo) => matchesAny(e, options, scope, memo);
        if (options.length === 1) return options[0].parts[0].ok;
        const tests = options.map(option => option.parts[0].ok);
        return (e, scope, memo) => {
            for (let i = 0; i < tests.length; i++) if (tests[i](e, scope, memo)) return true;
            return false;
        };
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
            const pseudo = pseudoToken(source);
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
                if (
                    arg !== undefined &&
                    !/^(?:not|is|has|where|nth-(?:last-)?(?:child|of-type))$/.test(key)
                )
                    return null;
                let score = 100;
                switch (key) {
                    case 'scope':
                        tests.push((e, scope) => e === (scope ?? nodeDocument(e).documentElement));
                        break;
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
                        tests.push(e => {
                            if (e === document.head) page.headSensitive = true;
                            return !e.childNodes.some(
                                child => child.nodeType === 1 || (child.nodeType === 3 && child.length)
                            );
                        });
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
                    case 'nth-last-child':
                    case 'first-of-type':
                    case 'last-of-type':
                    case 'only-of-type':
                    case 'nth-of-type':
                    case 'nth-last-of-type': {
                        const position = positionTest(key, arg, depth);
                        if (!position) return null;
                        score = position.score;
                        tests.push(position.ok);
                        break;
                    }
                    case 'has': {
                        if (depth > 2 || !arg || /:has\(/i.test(arg)) return null;
                        const options = selectors(arg, depth + 1, null, true);
                        if (!options.length) return null;
                        score = Math.max(...options.map(option => option.weight));
                        tests.push(e => {
                            if (e === document.documentElement || e === document.head)
                                page.headSensitive = true;
                            return matchesRelative(e, options);
                        });
                        break;
                    }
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
                                    alternatives = arrayFrom(keys);
                            }
                        }
                        const test = alternativesTest(options);
                        tests.push(key === 'not' ? (e, scope, memo) => !test(e, scope, memo) : test);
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
        const ok = compoundTest(tests);
        return { weight, index, alternatives: index === '*' ? alternatives : undefined, required, ok };
    }

    function selectors(input, depth = 0, cache = null, relative = false) {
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
                    if (relation !== ' ' || (!relative && !parts.length)) {
                        valid = false;
                        break;
                    }
                    relation = token;
                    continue;
                }

                if (dynamic) dynamic = 2;
                else if (
                    /:(hover|focus|checked|modal|open|popover-open|disabled|enabled)|\[\s*(checked|disabled|open|value|selected|style)\b/i.test(
                        token
                    )
                )
                    dynamic = /:(?:has|nth-(?:last-)?child)\(/i.test(token) ? 2 : 1;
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
            if (valid && parts.length && relation === ' ')
                result.push({ weight, parts, index, dynamic, alternatives });
        }
        return result;
    }

    function ancestorMatch(element, test, memo) {
        const first = element.parentElement;
        if (!first) return false;
        let results = memo.tables.get(test);
        if (!results && memo.tables.size < 96) {
            results = new Uint8Array((Math.min(lastId, LIMIT.nodes) >>> 2) + 1);
            memo.tables.set(test, results);
        }
        let index = 0;
        let matched = false;
        let depth = 0;
        for (let p = first; p && depth++ <= LIMIT.depth; p = p.parentElement) {
            if (results) {
                const id = memo.ids.get(p);
                if (id) {
                    const previous = (results[id >>> 2] >>> ((id & 3) * 2)) & 3;
                    if (previous) {
                        if (p === first) return previous === 2;
                        matched = previous === 2;
                        break;
                    }
                    if (p === first) index = id;
                } else if (p === first && memo.count < LIMIT.nodes) {
                    index = ++memo.count;
                    memo.ids.set(first, index);
                }
            }
            if (test(p, undefined, memo)) {
                matched = true;
                break;
            }
        }
        if (index) results[index >>> 2] |= (matched ? 2 : 1) << ((index & 3) * 2);
        return matched;
    }

    function matches(element, selector, scope, memo) {
        const parts = selector.parts;
        if (!element || !parts[parts.length - 1].ok(element, scope, memo)) return false;
        if (parts.length === 1) return true;
        if (parts.length === 2) {
            const relation = parts[1].relation;
            if (relation === '>') {
                const parent = element.parentElement;
                return !!parent && parts[0].ok(parent, scope, memo);
            }
            if (relation === ' ') {
                if (memo && !scope) return ancestorMatch(element, parts[0].ok, memo);
                let depth = 0;
                for (let p = element.parentElement; p && depth++ <= LIMIT.depth; p = p.parentElement)
                    if (parts[0].ok(p, scope)) return true;
                return false;
            }
        }
        return matchesChain(element, parts, scope);
    }

    function matchesAny(e, list, scope, memo) {
        for (let i = 0; i < list.length; i++) if (matches(e, list[i], scope, memo)) return true;
        return false;
    }
