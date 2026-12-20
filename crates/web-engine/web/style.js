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
        'letter-spacing',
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
            'small span strong sub sup time u var br button input textarea select output video canvas'
        ).split(' ')
    );
    const invisible = new Set(
        (
            'script style meta link title head base template source iframe frame ' +
            'frameset audio object embed math area param'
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

    function expand(property, value, rtl = false) {
        let key = property;
        if (key === 'container') {
            const [name, type = 'normal'] = value.split('/').map(part => part.trim());
            return [
                ['container-name', name],
                ['container-type', type],
            ];
        }
        if (key === 'grid-area' || key === 'grid-column' || key === 'grid-row')
            return areaValues(key, value);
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
        if (!shorthand.has(key)) return key === property ? null : [[key, value]];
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

    function parseDeclarations(source, accept) {
        const limit = source.includes('--') ? 1536 : 128;
        for (const token of splitOutside(source, ';').slice(0, limit)) {
            const i = token.indexOf(':');
            if (i <= 0) continue;
            const name = token.slice(0, i).trim();
            const key = name.startsWith('--') ? name : name.toLowerCase();
            const value = token.slice(i + 1).trim();
            if (/^[-a-z][-\w]*$/.test(key) && (value || key.startsWith('--')) && value.length <= 2048)
                accept(key, value);
        }
    }

    const styleIndex = new Map();
    const mediaCache = new Map();
    const interactions = { hover: false, focus: false, checked: false };
    const changes = new Set();

    function invalidateStyle(target) {
        if (lastStyles && (target === document.body || target === document.documentElement))
            lastStyles = null;
        page.stylesDirty = true;
        dirty();
    }

    function restyle(...elements) {
        for (let e of elements) {
            for (let i = 0; e && i <= LIMIT.depth * 2 + 2; i++) {
                if (changes.has(e)) break;
                changes.add(e);
                e = shadowCount ? logicalParent(e) : e.parentNode;
            }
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

    function applicable(el) {
        const result = [];
        let lists = 0;

        function collect(list) {
            if (!list?.length) return;
            lists++;
            for (let i = 0; i < list.length; i++) result.push(list[i]);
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
        if (typeof query !== 'string') return true;
        if (mediaCache.has(query)) return mediaCache.get(query);
        const value = mediaMatches(query);
        mediaCache.set(query, value);
        return value;
    }

    function addStyle(
        text,
        outer = [],
        depth = 0,
        base = null,
        parts = new Map(),
        group = null,
        filtered = false
    ) {
        if (depth > 8 || styles.length >= LIMIT.styles) {
            if (text) page.incomplete = true;
            return;
        }
        let s = text;
        let lower;
        if (depth === 0) {
            if (s.includes('/*')) s = s.replace(/\/\*[\s\S]*?\*\//g, '');
            lower = s.toLowerCase();
            if (lower.includes('@charset') || lower.includes('@import') || lower.includes('@namespace'))
                s = s.replace(/@(charset|import|namespace)\b[^;{}]*;/gi, '');
            if (lower.includes('@layer')) s = s.replace(/@layer\s+[-\w.\s,]+;/gi, '');
        }
        page.stylesDirty = true;
        if (
            depth === 0 &&
            !filtered &&
            !group?.scope &&
            (!page.scripts || page.reduceStyles) &&
            s.length > 4096
        ) {
            const keys = pageKeys();
            if (keys) s = port.filterStyles(s, keys) ?? s;
        }
        if (depth === 0)
            for (const k of Object.keys(interactions))
                if (!interactions[k] && lower.includes(':' + k)) interactions[k] = true;
        if (!group && postponeMedia(s, outer, depth, base)) return;
        for (let i = 0; i < s.length; ) {
            const begin = s.indexOf('{', i);
            if (begin < 0) break;
            if (styles.length >= LIMIT.styles) {
                page.incomplete = true;
                break;
            }
            const selector = s.slice(i, begin).trim();
            const end = cssBlockEnd(s, begin);
            if (end < 0) break;
            const value = s.slice(begin + 1, end);
            i = end + 1;
            if (selector.startsWith('@media')) {
                addStyle(value, [...outer, selector.slice(6).trim()], depth + 1, base, parts, group);
            } else if (/^@container\b/i.test(selector)) {
                addStyle(value, [...outer, containerQuery(selector)], depth + 1, base, parts, group);
            } else if (selector.startsWith('@supports')) {
                if (supported(selector.slice(9))) addStyle(value, outer, depth + 1, base, parts, group);
            } else if (/^@property\s/i.test(selector)) {
                if (!group?.scope && outer.every(activeMedia)) registerPropertyRule(selector, value);
            } else if (selector.startsWith('@layer'))
                addStyle(value, outer, depth + 1, base, parts, group);
            else if (!selector.startsWith('@')) {
                if (value.includes('{')) nestedStyles(selector, value, outer, base, parts, group);
                else addDeclarations(selector, value, outer, base, parts, group);
            }
        }
    }

    function addDeclarations(selector, value, outer, base, parts, group) {
        if (!value.includes(':')) return;
        if (styles.length >= LIMIT.styles) {
            page.incomplete = true;
            return;
        }
        const declarations = declarationBlock(value, base);
        if (group?.scope) {
            scopedRules(group, selector, declarations, outer, parts);
            return;
        }
        if (/^[.#][\w-]+$/.test(selector)) {
            indexStyle(
                { index: selector, weight: selector[0] === '#' ? 10000 : 100 },
                declarations,
                outer,
                group
            );
            return;
        }
        for (const rule of stylesheetSelectors(selector, parts)) {
            if (styles.length >= LIMIT.styles) {
                page.incomplete = true;
                break;
            }
            indexStyle(rule, declarations, outer, group);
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
        const candidates = shadowCount ? componentStyles(el) : applicable(el);
        for (let i = 0; i < candidates.length; i++) {
            const entry = candidates[i];
            if (entry === previous) continue;
            previous = entry;
            if (entry.rule.dynamic) el._sensitive = Math.max(el._sensitive || 0, entry.rule.dynamic);
            if (
                (!entry.media.length ||
                    entry.media.every(query =>
                        typeof query === 'string' ? activeMedia(query) : containerMatches(el, query)
                    )) &&
                (!entry.rule.parts || matches(el, entry.rule, undefined, cache?.memo))
            )
                matched.push(entry);
        }
        const align = el.getAttribute('align')?.toLowerCase();
        const hints = tableHints(el);
        const presentationColor = el._ns === svgNamespace && el.getAttribute('color');
        const popup = el.hasAttribute('popover');
        const dialog = el.localName === 'dialog';
        let table, key;
        const effects = animations.get(el);
        const host = shadowCount && shadowByHost.has(el) && customName(el.localName);
        const slot = el.localName === 'slot' && slotContents.has(el);
        if (
            cache &&
            !effects &&
            !popup &&
            !dialog &&
            !presentationColor &&
            (!el._inline || page.reduceStyles)
        ) {
            const ancestor = parent ?? normal;
            const literal = el._inline ? stringify(el._inline) : '';
            if (literal.length <= 384) {
                table = cache.get(ancestor);
                if (!table) cache.set(ancestor, (table = new Map()));
                const dir = el.getAttribute('dir');
                key =
                    el.localName +
                    (host ? ':host:' : slot ? ':slot:' : ':') +
                    (dir === 'rtl' || dir === 'ltr' ? dir : '') +
                    ':' +
                    (align || '') +
                    ':' +
                    (hints ? hints.join(';') : '') +
                    (el.localName === 'input' ? ':' + el.type.toLowerCase() : '') +
                    ' ' +
                    matched.map(entryKey).join(' ') +
                    '|' +
                    literal;
                let found = table.get(key);
                if (!found && cache.previous) {
                    found = cache.previous.get(ancestor)?.get(key);
                    if (found) table.set(key, found);
                }
                if (found) {
                    if (!parent) page.rootFont = found.font;
                    return found;
                }
            }
        }
        let imageBase, maskBase;
        let inheritsInk = true;
        const raw = Object.create(null),
            scores = Object.create(null);
        const base = parent?.raw || normal;
        for (const key of inherited) if (base[key] != null) raw[key] = base[key];
        const dir = el.getAttribute('dir');
        if (dir === 'rtl' || dir === 'ltr') raw.direction = dir;
        raw.display = slot ? 'contents' : inlineTags.has(el.localName) || host ? 'inline' : 'block';

        const inline =
            page.inlineStyle && !page.noStyle && el._inline ? inlineProperties(el._inline) : null;

        const vars = customScope(parent?.vars ?? null, matched, inline);

        function assign(name, value, score, url) {
            if (value == null || (scores[name] ?? -3) > score) return;
            if (name === 'color') inheritsInk = value === 'inherit' || value === 'unset';
            if (name === 'background-image') imageBase = url;
            if (name === 'mask-image') maskBase = url;
            raw[name] = value === 'inherit' ? base[name] : value;
            scores[name] = score;
        }

        function applyProperty(key, token, weight, url) {
            const value = propertyValue(token);
            const score = weight + (value === token ? 0 : 5000000);
            const resolved = resolveVars(value, vars);
            const properties = expand(key, resolved, raw.direction === 'rtl');
            if (properties === null) assign(key, resolved, score, url);
            else for (const [name, part] of properties) assign(name, part, score, url);
        }

        function applyBlock(block, weight) {
            for (let i = 0; i < block.length; i += 2)
                applyProperty(block[i], block[i + 1], weight, block.base);
        }

        function apply(pairs, weight) {
            for (const [name, value] of pairs) applyProperty(name, value, weight);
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
        for (const { rule, declarations } of matched) applyBlock(declarations, rule.weight);
        if (inline) applyBlock(inline, 2000000);
        if (effects && !page.noStyle)
            for (const animation of effects) apply(animationProperties(animation.effect, raw), 3000000);
        if ((popup && hiddenPopover(el)) || (dialog && !el.open && !openPopovers.has(el)))
            raw.display = 'none';
        if (el === document.documentElement) page.rootFont = 16;
        const font = clamp(px(raw['font-size'], parent?.font || 16) || parent?.font || 16, 10, 64);
        if (!parent) page.rootFont = font;
        raw['font-size'] = font + 'px';
        const tracking = raw['letter-spacing'];
        if (tracking && tracking !== 'normal' && !tracking.endsWith('px'))
            raw['letter-spacing'] = px(tracking, font) + 'px';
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
        if (r.contain && /(?:^|\s)(?:size|strict)(?:$|\s)/i.test(r.contain)) result.contain_size = true;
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
        if (r['box-shadow']) style.shadows = boxShadows(r['box-shadow'], style);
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
