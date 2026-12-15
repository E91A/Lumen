    function propertyName(key) {
        const value = String(key);
        return value.startsWith('--') ? value : hyphen(value);
    }

    const sides = ['top', 'right', 'bottom', 'left'];
    const inherited = [
        'color',
        'direction',
        'font-family',
        'font-size',
        'font-weight',
        'line-height',
        'text-align',
        'text-decoration',
        'white-space',
        'visibility',
        'text-transform',
        'list-style-type',
    ];
    const inlineTags = new Set(
        (
            'a abbr b bdi bdo cite code data del em i img svg ins kbd label mark q s samp ' +
            'small span strong sub sup time u var br button input textarea select output'
        ).split(' ')
    );
    const invisible = new Set(
        (
            'script style meta link title head base template source iframe frame ' +
            'frameset audio video canvas object embed math area param'
        ).split(' ')
    );
    const interactive = new Set(['button', 'input', 'textarea', 'select', 'summary']);
    const normal = Object.freeze({
        color: '#20242a',
        'font-size': '16px',
        'font-weight': '400',
        'line-height': 'normal',
        'text-align': 'left',
        'white-space': 'normal',
        visibility: 'visible',
    });
    const buttonDefaults = Object.entries({
        width: 'auto',
        background: '#f1f3f5',
        'text-align': 'center',
        'font-weight': '600',
    });
    const ua = [
        ['body', { margin: '8px' }],
        ['li', { display: 'list-item' }],
        ['center', { 'text-align': 'center' }],
        ['p, blockquote, pre, ul, ol, dl', { margin: '1em 0' }],
        ['blockquote, ul, ol', { 'padding-left': '2em' }],
        ['h1', { margin: '.67em 0', 'font-size': '2em', 'font-weight': 'bold' }],
        ['h2', { margin: '.83em 0', 'font-size': '1.5em', 'font-weight': 'bold' }],
        ['h3', { margin: '1em 0', 'font-size': '1.17em', 'font-weight': 'bold' }],
        ['h4, h5, h6', { margin: '1.2em 0', 'font-weight': 'bold' }],
        ['strong, b, th', { 'font-weight': 'bold' }],
        ['pre, code, kbd, samp', { 'font-family': 'monospace', 'font-size': '14px' }],
        ['pre', { 'white-space': 'pre-wrap' }],
        ['a', { color: '#195da8', 'text-decoration': 'underline' }],
        ['small', { 'font-size': '.83em' }],
        ['hr', { height: '1px', background: '#d6dae0', margin: '1em 0' }],
        [
            'button, input, textarea, select',
            {
                'box-sizing': 'border-box',
                'font-size': '14px',
                color: '#1d2630',
                padding: '7px 12px',
                border: '1px solid #bec5cc',
                'border-radius': '5px',
                background: '#fff',
            },
        ],
        ['button', { background: '#f1f3f5', 'text-align': 'center', 'font-weight': '600' }],
        ['input', { width: '200px' }],
        ['textarea', { height: '84px' }],
        ['table', { display: 'table', 'text-align': 'left', 'border-spacing': '2px' }],
        ['caption', { 'text-align': 'center' }],
        ['tr', { display: 'table-row' }],
        ['td, th', { display: 'table-cell', padding: '1px' }],
        ['th', { 'text-align': 'center' }],
    ];
    const shorthand = new Set([
        'padding',
        'margin',
        'inset',
        'gap',
        'place-items',
        'flex-flow',
        'background',
        'flex',
        'font',
        'list-style',
    ]);

    function expand(key, value, rtl = false) {
        if (key === 'grid-area') return areaValues(value);
        if (key.startsWith('-webkit-mask')) key = key.slice(8);
        if (key === 'mask')
            return background(value)
                .filter(([name]) => name !== 'background-color')
                .map(([name, value]) => [name.replace('background-', 'mask-'), value]);
        if (key === 'border' || key.startsWith('border-')) return borderValues(key, value, rtl);
        if (key === 'overflow') {
            const [x, y = x] = splitOutside(value, /\s/);
            return [
                ['overflow-x', x],
                ['overflow-y', y],
            ];
        }
        if (key.includes('inline') || key.includes('block')) {
            const logical = /^(margin|padding|inset)-(inline|block)(?:-(start|end))?$/.exec(key);
            if (logical) {
                const prefix = logical[1] === 'inset' ? '' : logical[1] + '-';
                const [start, end] =
                    logical[2] === 'inline'
                        ? rtl
                            ? ['right', 'left']
                            : ['left', 'right']
                        : ['top', 'bottom'];
                if (logical[3]) return [[prefix + (logical[3] === 'start' ? start : end), value]];
                const [a, b = a] = splitOutside(value, /\s/);
                return [
                    [prefix + start, a],
                    [prefix + end, b],
                ];
            }
            key = key.replace(
                /^(min-|max-)?(block|inline)-size$/,
                (_, p, k) => (p || '') + (k === 'block' ? 'height' : 'width')
            );
        }
        if (!shorthand.has(key)) return [[key, value]];
        const words = splitOutside(value, /\s/);
        if (['padding', 'margin', 'inset'].includes(key) && words.length > 0 && words.length <= 4) {
            const [a, b = a, c = a, d = b] = words;
            return sides.map((side, i) => [key === 'inset' ? side : key + '-' + side, [a, b, c, d][i]]);
        }
        if (key === 'list-style')
            return [['list-style-type', words.includes('none') ? 'none' : words[0]]];
        if (key === 'gap')
            return [
                ['row-gap', words[0]],
                ['column-gap', words[1] || words[0]],
            ];
        if (key === 'place-items')
            return [
                ['align-items', words[0]],
                ['justify-items', words[1] || words[0]],
            ];
        if (key === 'flex-flow')
            return [
                ['flex-direction', words[0]],
                ['flex-wrap', words[1] || 'nowrap'],
            ];
        if (key === 'background') return background(value);
        if (key === 'flex') {
            const numbers =
                value === 'none' ? ['0', '0', 'auto'] : value === 'auto' ? ['1', '1', 'auto'] : words;
            return [
                ['flex-grow', numbers[0]],
                ['flex-shrink', numbers[1] || '1'],
                ['flex-basis', numbers[2] || '0%'],
            ];
        }
        if (key === 'font') {
            const i = words.findIndex(v => /^\d+(?:\.\d+)?(?:em|rem|px|pt)/.test(v));
            if (i >= 0) {
                const [size, line] = words[i].split('/');
                const weight = words.slice(0, i).find(s => /^(bold|\d00)$/.test(s)) || '400';
                return [
                    ['font-weight', weight],
                    ['font-size', size],
                    ['line-height', line || 'normal'],
                    ['font-family', words.slice(i + 1).join(' ')],
                ];
            }
        }
        return [[key, value]];
    }

    function parseDeclarations(source, result = []) {
        const limit = source.includes('--') ? 1536 : 128;
        for (const token of splitOutside(source, /;/).slice(0, limit)) {
            const i = token.indexOf(':');
            if (i <= 0) continue;
            const name = token.slice(0, i).trim();
            const key = name.startsWith('--') ? name : name.toLowerCase();
            const value = token.slice(i + 1).trim();
            if (/^[-a-z][-\w]*$/.test(key) && (value || key.startsWith('--')) && value.length <= 2048)
                result.push([key, value]);
        }
        return result;
    }

    const styleIndex = new Map();
    const mediaCache = new Map();
    const interactions = { hover: false, focus: false, checked: false };
    const changes = new Set();

    function invalidateStyle() {
        page.stylesDirty = true;
        dirty();
    }

    function restyle(...elements) {
        if (!page.scripts)
            for (let e of elements) {
                for (let i = 0; e && i <= LIMIT.depth + 1; i++, e = e.parentNode) changes.add(e);
            }
        page.statesDirty = true;
        dirty();
    }

    function indexStyle(rule, declarations, media, group) {
        if (!canMatch(rule)) return;
        const entry = { rule, declarations, media, order: group ? group.order++ : styleOrder++ };
        styles.push(entry);
        if (rule.alternatives) {
            for (const key of rule.alternatives) registerStyle(entry, key);
        } else registerStyle(entry, rule.index);
    }

    function registerStyle(entry, key) {
        const { rule } = entry;
        let list = styleIndex.get(key);
        if (!list) styleIndex.set(key, (list = []));
        const direct =
            rule.parts?.at(-1)?.relation === '>' && rule.parts.length > 1
                ? rule.parts.at(-2).index
                : '*';
        if (direct === '*') list.push(entry);
        else {
            const parents = (list.parents ??= new Map());
            let children = parents.get(direct);
            if (!children) parents.set(direct, (children = []));
            children.push(entry);
        }
    }

    function styleKeys(el, add) {
        add(el.localName);
        if (el.id) add('#' + el.id);
        if (el.className) for (const name of classesOf(el)) add('.' + name);
        for (const name in el._attributes) add('[' + name + ']');
    }

    let candidates;
    const pendingAttributes = new Map();

    function recordData(el, name) {
        if (name.length > 64) return;
        let values = candidates.data.get(name);
        if (values === null) return;
        if (!values) {
            if (candidates.data.size >= 96) return;
            candidates.data.set(name, (values = new Set()));
        }
        const value = el.getAttribute(name);
        if (typeof value !== 'string' || value.length > 96 || values.size >= 8)
            candidates.data.set(name, null);
        else values.add(value);
    }

    function inactiveData(rule) {
        if (!rule.parts) return false;
        for (const part of rule.parts) {
            if (!part.required) continue;
            for (const [name, value] of part.required) {
                const known = candidates.data.get(name);
                if (known && !known.has(value)) {
                    pendingAttributes.set(name, known);
                    return true;
                }
            }
        }
        return false;
    }

    function activateData(el, name) {
        const previous = pendingAttributes.get(name);
        if (previous && !previous.has(el.getAttribute(name))) {
            styleKeysChanged();
            invalidateSheets();
        }
    }

    function indexCandidate(el, key) {
        if (page.reduceStyles) {
            if (key[0] === '[') {
                if (key.startsWith('[data-')) recordData(el, key.slice(1, -1));
                return;
            }
            if (candidates.map.size < 4096) candidates.map.set(key, null);
            else candidates.capped = true;
            return;
        }
        const found = candidates.map.get(key);
        if (found === null) return;
        if (found) {
            if (found.length === 6) candidates.map.set(key, null);
            else found.push(el);
        } else if (candidates.map.size < 4096) candidates.map.set(key, [el]);
        else candidates.capped = true;
    }

    function canMatch(rule) {
        if (page.reduceStyles && candidates && inactiveData(rule)) return false;
        if (
            !candidates ||
            rule.dynamic ||
            rule.index === '*' ||
            (page.reduceStyles && rule.index[0] === '[')
        )
            return true;
        const list = candidates.map.get(rule.index);
        if (list === undefined) return candidates.capped;
        if (!list || !rule.parts) return true;
        return list.some(el => matches(el, rule));
    }

    function applicable(el) {
        const result = [];
        let lists = 0;

        function collect(list) {
            if (!list?.length) return;
            lists++;
            for (const entry of list) result.push(entry);
        }

        function add(key) {
            const list = styleIndex.get(key);
            if (!list) return;
            collect(list);
            if (list.parents && el.parentElement)
                styleKeys(el.parentElement, parent => collect(list.parents.get(parent)));
        }

        add('*');
        styleKeys(el, add);
        if (lists > 1 || lateRules) result.sort((a, b) => a.order - b.order);
        return result;
    }

    function activeMedia(query) {
        if (mediaCache.has(query)) return mediaCache.get(query);
        const value = mediaMatches(query);
        mediaCache.set(query, value);
        return value;
    }

    let staticNames;

    function pageKeys() {
        if (staticNames !== undefined) return staticNames;
        const names = new Set();
        const attributes =
            page.scripts && !page.reduceStyles
                ? null
                : new Set(['@', '@open', '@checked', '@value', '@disabled', '@selected', '@style']);
        if (attributes)
            candidates = { map: new Map(), capped: false, data: page.reduceStyles ? new Map() : null };
        walkTree(document, el => {
            if (el.nodeType !== 1) return;
            if (attributes) {
                styleKeys(el, key => {
                    indexCandidate(el, key);
                    if (key[0] !== '[') names.add(key);
                });
            } else {
                names.add(el.localName);
                if (el.id) names.add('#' + el.id);
                if (el.className) for (const name of classesOf(el)) names.add('.' + name);
            }
            if (attributes && attributes.size <= 512) {
                for (const name in el._attributes) {
                    if (name.length <= 96) attributes.add('@' + name);
                    if (attributes.size > 512) break;
                }
            }
        });
        staticNames = [...names].join('\n');
        if (attributes && attributes.size <= 512 && names.size + attributes.size < 4096) {
            const extra = [...attributes].join('\n');
            if (extra.length + staticNames.length < 45000) staticNames += '\n' + extra;
        }
        return staticNames;
    }

    function addStyle(text, outer = [], depth = 0, base = null, parts = new Map(), group = null) {
        if (depth > 8 || styles.length >= LIMIT.styles) {
            if (text) page.incomplete = true;
            return;
        }
        let s = text
            .replace(/\/\*[\s\S]*?\*\//g, '')
            .replace(/@(charset|import|namespace)\b[^;{}]*;/gi, '')
            .replace(/@layer\s+[-\w.\s,]+;/gi, '');
        page.stylesDirty = true;
        if (depth === 0 && !group?.scope && (!page.scripts || page.reduceStyles) && s.length > 4096) {
            const keys = pageKeys();
            if (keys) s = port.filterStyles(s, keys) ?? s;
        }
        if (depth === 0) {
            for (const k of Object.keys(interactions))
                if (new RegExp(':' + k, 'i').test(s)) interactions[k] = true;
        }
        if (!group && postponeMedia(s, outer, depth, base)) return;
        for (let i = 0; i < s.length; ) {
            const begin = s.indexOf('{', i);
            if (begin < 0) break;
            if (styles.length >= LIMIT.styles) {
                page.incomplete = true;
                break;
            }
            const selector = s.slice(i, begin).trim();
            let braces = 1,
                end = begin + 1,
                quote = '';
            for (; end < s.length && braces; end++) {
                const c = s[end];
                if (c === '\\') {
                    end++;
                    continue;
                }
                if (quote) {
                    if (c === quote) quote = '';
                } else if (c === '"' || c === "'") quote = c;
                else if (c === '{') braces++;
                else if (c === '}') braces--;
            }
            const value = s.slice(begin + 1, end - 1);
            i = end;
            if (selector.startsWith('@media')) {
                addStyle(value, [...outer, selector.slice(6).trim()], depth + 1, base, parts, group);
            } else if (selector.startsWith('@supports')) {
                if (supported(selector.slice(9))) addStyle(value, outer, depth + 1, base, parts, group);
            } else if (selector.startsWith('@layer'))
                addStyle(value, outer, depth + 1, base, parts, group);
            else if (!selector.startsWith('@')) {
                if (!value.includes(':')) continue;
                const declarations = [];
                declarations.source = value;
                if (base) declarations.base = base;
                if (group?.scope) {
                    scopedRules(group, selector, declarations, outer, parts);
                    continue;
                }
                if (/^[.#][\w-]+$/.test(selector)) {
                    indexStyle(
                        { index: selector, weight: selector[0] === '#' ? 10000 : 100 },
                        declarations,
                        outer,
                        group
                    );
                    continue;
                }
                for (const rule of selectors(selector, 0, parts)) {
                    if (styles.length >= LIMIT.styles) {
                        page.incomplete = true;
                        break;
                    }
                    indexStyle(rule, declarations, outer, group);
                }
            }
        }
    }

    const defaults = Object.create(null);
    for (const [selector, props] of ua) {
        const rules = Object.entries(props);
        for (const tag of selector.split(', ')) (defaults[tag] ??= []).push(rules);
    }

    function compute(el, parent, cache = null) {
        const matched = [];
        let previous;
        for (const entry of shadowCount ? componentStyles(el) : applicable(el)) {
            if (entry === previous) continue;
            previous = entry;
            if (entry.rule.dynamic && !page.scripts)
                el._sensitive = Math.max(el._sensitive || 0, entry.rule.dynamic);
            if (
                (!entry.media.length || entry.media.every(activeMedia)) &&
                (!entry.rule.parts || matches(el, entry.rule))
            )
                matched.push(entry);
        }
        const align = el.getAttribute('align')?.toLowerCase();
        const hints = tableHints(el);
        const presentationColor = el._ns === svgNamespace && el.getAttribute('color');
        const popup = el.hasAttribute('popover');
        const dialog = el.localName === 'dialog';
        let table, key;
        if (cache && parent && !el._inline && !popup && !dialog && !presentationColor) {
            table = cache.get(parent);
            if (!table) cache.set(parent, (table = new Map()));
            key =
                el.localName +
                ':' +
                (el.getAttribute('dir') || '') +
                ':' +
                (align || '') +
                ':' +
                (hints ? hints.join(';') : '') +
                (el.localName === 'input' ? ':' + el.type.toLowerCase() : '') +
                ' ' +
                matched.map(entry => entry.order).join(' ');
            if (table.has(key)) return table.get(key);
        }
        let imageBase, maskBase;
        let inheritsInk = true;
        const raw = Object.create(null),
            scores = Object.create(null);
        const base = parent?.raw || normal;
        for (const key of inherited) if (base[key] != null) raw[key] = base[key];
        const dir = el.getAttribute('dir');
        if (dir === 'rtl' || dir === 'ltr') raw.direction = dir;
        raw.display =
            inlineTags.has(el.localName) ||
            (shadowCount && shadowByHost.has(el) && customName(el.localName))
                ? 'inline'
                : 'block';
        if (el.localName === 'slot' && slotContents.has(el)) raw.display = 'contents';

        const inline =
            page.inlineStyle && !page.noStyle && el._inline ? Object.entries(el._inline) : null;

        const vars = customScope(parent?.vars ?? null, matched, inline);

        function apply(declarations, weight) {
            for (const [key, value] of declarations) {
                const important = /\s*!important\s*$/i.test(value);
                const score = weight + (important ? 5000000 : 0);
                const v = value.replace(/\s*!important\s*$/i, '');
                for (const [name, val] of expand(key, resolveVars(v, vars), raw.direction === 'rtl')) {
                    if (val == null || (scores[name] ?? -3) > score) continue;
                    if (name === 'color') inheritsInk = val === 'inherit' || val === 'unset';
                    if (name === 'background-image') imageBase = declarations.base;
                    if (name === 'mask-image') maskBase = declarations.base;
                    raw[name] = val === 'inherit' ? base[name] : val;
                    scores[name] = score;
                }
            }
        }

        if (defaults[el.localName]) for (const props of defaults[el.localName]) apply(props, -2);
        if (hints) apply(hints, -1);
        if (presentationColor) apply([['color', presentationColor]], -1);
        if (dialog || (popup && openPopovers.has(el))) {
            const modal = modalStack.includes(el);
            const floating = modal || openPopovers.has(el);
            apply(
                [
                    ['position', floating ? 'fixed' : 'absolute'],
                    ['inset', floating ? '0' : 'auto 0'],
                    ['margin', 'auto'],
                    ['padding', dialog ? '1em' : '4px'],
                    ['border', dialog ? '3px solid currentColor' : '1px solid currentColor'],
                    ['background-color', '#fff'],
                    ['color', '#20242a'],
                    ['overflow', 'auto'],
                    ['max-width', 'calc(100% - 32px)'],
                    ['max-height', 'calc(100% - 32px)'],
                    ['box-sizing', 'border-box'],
                ],
                -2
            );
        }
        if (el.localName === 'input' && ['submit', 'button', 'reset'].includes(el.type.toLowerCase()))
            apply(buttonDefaults, -2);
        if (
            el.localName !== 'table' &&
            align &&
            /^(?:center|left|right|justify)$/.test(align) &&
            /^(?:p|div|h[1-6]|table|tr|th|td|caption|thead|tbody|tfoot)$/.test(el.localName)
        )
            raw['text-align'] = align;
        for (const { rule, declarations } of matched) apply(declarations, rule.weight);
        if (inline) apply(inline, 2000000);
        if ((popup && hiddenPopover(el)) || (dialog && !el.open && !openPopovers.has(el)))
            raw.display = 'none';
        const font = clamp(px(raw['font-size'], parent?.font || 16) || parent?.font || 16, 10, 64);
        raw['font-size'] = font + 'px';
        if (!parent) page.rootFont = font;
        const lh = raw['line-height'];
        const line = Math.round(
            clamp(
                !lh || lh === 'normal'
                    ? font * 1.41
                    : /^\d*\.?\d+$/.test(lh)
                      ? Number(lh) * font
                      : px(lh, font),
                11,
                128
            )
        );
        const inheritedInk = parent?.ink ?? 0xff20242a;
        const ink = inheritsInk ? inheritedInk : color(raw.color, inheritedInk, inheritedInk);
        const background = color(raw['background-color'], 0, ink);
        const fontIndex = fontId(raw, font);
        const result = { raw, vars, font, line, ink, background, fontIndex, imageBase, maskBase };
        if (table) table.set(key, result);
        return result;
    }

    function boxCSS(style) {
        const { raw: r, font } = style;
        const convert = k => layoutUnit(r[k], font);
        const result = { display: r.display };
        if (r['box-sizing'] !== 'border-box') result.content_box = true;
        for (const key of ['', 'min-', 'max-']) {
            const w = convert(key + 'width'),
                h = convert(key + 'height');
            if (w != null || h != null) result[key ? key.slice(0, -1) : 'size'] = [w, h];
        }
        for (const key of ['padding', 'margin', 'inset']) {
            const values = sides.map(side => {
                const name = key === 'inset' ? side : key + '-' + side;
                if (r[name] === 'auto' || key === 'inset') return convert(name);
                return convert(name) ?? 0;
            });
            if (values.some(v => (key === 'inset' ? v != null : v !== 0))) result[key] = values;
        }
        offsets(style, result);
        borderMetrics(style, result);
        if (r['row-gap'] || r['column-gap'])
            result.gap = [convert('row-gap') || 0, convert('column-gap') || 0];
        for (const [field, key] of [
            ['direction', 'flex-direction'],
            ['wrap', 'flex-wrap'],
            ['align', 'align-items'],
            ['align_self', 'align-self'],
            ['align_content', 'align-content'],
            ['justify', 'justify-content'],
            ['justify_items', 'justify-items'],
        ])
            if (r[key]) result[field] = r[key];
        for (const k of ['grow', 'shrink'])
            if (r['flex-' + k]) result[k] = clamp(r['flex-' + k], 0, 100);
        if (r['flex-basis']) result.basis = convert('flex-basis');
        if (r['grid-template-columns']) result.columns = tracks(r['grid-template-columns'], font);
        if (r['grid-template-rows']) result.rows = tracks(r['grid-template-rows'], font);
        if (r['grid-auto-flow'] || r['grid-auto-columns'] || r['grid-auto-rows'])
            result.implicit = implicitTracks(r, font);

        if (r['aspect-ratio']) {
            const [a, b = 1] = r['aspect-ratio'].split('/').map(Number);
            if (a > 0 && b > 0) result.aspect = a / b;
        }
        return result;
    }
