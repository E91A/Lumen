    const numericControls = '€\x81‚ƒ„…†‡ˆ‰Š‹Œ\x8dŽ\x8f\x90‘’“”•–—˜™š›œ\x9džŸ';

    function numericReference(key) {
        const decimal = key[1] !== 'x' && key[1] !== 'X';
        const n = parseInt(key.slice(decimal ? 1 : 2), decimal ? 10 : 16);
        if (!n || n > 0x10ffff || (n >= 0xd800 && n <= 0xdfff)) return '�';
        if (n >= 0x80 && n <= 0x9f) return numericControls[n - 0x80];
        return String.fromCodePoint(n);
    }

    function unescapeHTML(s, attribute = false) {
        if (!s.includes('&')) return s;
        return s.replace(
            /&(#(?:[xX][a-fA-F0-9]+|\d+)|[a-zA-Z][a-zA-Z0-9]{0,30});?/g,
            (all, key, index) => {
                if (key[0] === '#') return numericReference(key);
                if (all.endsWith(';')) {
                    const exact = port.character(key + ';');
                    if (exact !== undefined) return exact;
                }
                for (let length = Math.min(6, key.length); length >= 2; --length) {
                    if (
                        attribute &&
                        (length < key.length || /[=a-zA-Z0-9]/.test(s[index + length + 1] || ''))
                    )
                        break;
                    const legacy = port.character(key.slice(0, length));
                    if (legacy !== undefined) return legacy + all.slice(length + 1);
                }
                return all;
            }
        );
    }

    const voidTags = new Set(
        'area base br col embed hr img input link meta param source track wbr'.split(' ')
    );
    const headTags = new Set([
        'title',
        'base',
        'style',
        'script',
        'link',
        'meta',
        'template',
        'noscript',
    ]);
    const rawTags = new Set('script style title textarea noscript'.split(' '));
    const escapeHTML = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

    function serialize(n) {
        if (n.nodeType === 3) return escapeHTML(n.data);
        if (n.nodeType === 8) return '<!--' + n.data + '-->';
        const attrs = Object.entries(n._attributes)
            .map(([k, v]) => ' ' + k + '="' + escapeHTML(v).replace(/"/g, '&quot;') + '"')
            .join('');
        const start = '<' + n.localName + attrs + '>';
        return voidTags.has(n.localName) ? start : start + n.innerHTML + '</' + n.localName + '>';
    }

    function whitespace(code) {
        return code === 32 || code === 9 || code === 10 || code === 12 || code === 13;
    }

    function tagEnd(source, i) {
        let unquoted = false;
        for (; i < source.length; i++) {
            const c = source.charCodeAt(i);
            if (c === 62) return i;
            if (whitespace(c)) {
                unquoted = false;
                continue;
            }
            if (c !== 61 || unquoted) continue;
            do ++i;
            while (whitespace(source.charCodeAt(i)));
            const first = source[i];
            if (first === '>') return i;
            if (first === '"' || first === "'") {
                i = source.indexOf(first, i + 1);
                if (i < 0) return -1;
            } else unquoted = true;
        }
        return -1;
    }

    function readAttributes(el, raw) {
        if (!raw) return;
        const attr =
            /([^\t\n\f\r />=]+)(?:[\t\n\f\r ]*=[\t\n\f\r ]*(?:"([^"]*)"|'([^']*)'|([^\t\n\f\r >]+)))?/g;
        let match,
            count = 0,
            invalid = false;
        while ((match = attr.exec(raw)) && count++ < 64) {
            const key = match[1].toLowerCase();
            if (/["'<]/.test(key)) {
                invalid = true;
                continue;
            }
            const value = unescapeHTML(match[2] ?? match[3] ?? match[4] ?? '', true);
            const limit =
                (['img', 'script'].includes(el.localName) && key === 'src') ||
                (el.localName === 'video' && key === 'poster') ||
                (el.localName === 'link' && key === 'href')
                    ? 163900
                    : 8192;
            if (key.length > 96 || value.length > limit || el._attributes[key] !== undefined) {
                if (key === 'integrity') invalidAssets.add(el);
                invalid = true;
                continue;
            }
            if (key === 'style' && page.inlineStyle) el.setAttribute(key, value);
            else storeAttribute(el, key, value);
        }
        if (count > 64) invalidAssets.add(el);
        readNonce(el, invalid || count > 64 || raw.includes('<'));
    }

    function vectorEnd(source, pos) {
        let depth = 1;
        while (pos < source.length) {
            const begin = source.indexOf('<', pos);
            if (begin < 0) break;
            const skip = source.startsWith('<!--', begin)
                ? '-->'
                : source.startsWith('<![CDATA[', begin)
                  ? ']]>'
                  : '';
            if (skip) {
                const end = source.indexOf(skip, begin + 4);
                if (end < 0) break;
                pos = end + skip.length;
                continue;
            }
            const end = tagEnd(source, begin + 1);
            if (end < 0) break;
            const tag = source.slice(begin + 1, end).trim();
            pos = end + 1;
            if (/^\/svg\s*$/i.test(tag) && !--depth) return pos;
            if (/^svg(?:\s|$)/i.test(tag) && !tag.endsWith('/')) depth++;
        }
        return source.length;
    }

    function parseHTML(source, root, fragment = false) {
        const owner = nodeDocument(root);
        const inactive = owner !== document;
        const stack = [fragment ? root : owner.head];
        const tags = [];
        let here = stack[0];
        let templates = 0;

        function beginBody() {
            stack.length = 1;
            here = stack[0] = owner.body;
        }

        let i = 0;

        function append(parent, child) {
            if (inactive) adoptTree(child, owner);
            child.parentNode = parent;
            parent.childNodes.push(child);
        }

        function text(s) {
            if (!s.length) return;
            if (!fragment && here === owner.head && !/^\s+$/.test(s)) beginBody();
            if (
                !fragment &&
                !page.scripts &&
                /^\s+$/.test(s) &&
                ['head', 'html', 'ul', 'ol', 'select', 'thead', 'tbody', 'tr', 'table'].includes(
                    here.localName
                )
            ) {
                if ((here.localName === 'ul' || here.localName === 'ol') && here.lastChild)
                    here._itemSpacing = true;
                return;
            }
            if (
                page.scripts ||
                !/^\s+$/.test(s) ||
                ['pre', 'code', 'textarea'].includes(here.localName)
            )
                append(here, new Text(unescapeHTML(s)));
            else append(here, new Text(' '));
        }

        const maxNodes = fragment || inactive ? LIMIT.nodes - 8 : LIMIT.markup;
        while (i < source.length && lastId < idLimit(maxNodes)) {
            if (source[i] !== '<') {
                const j = source.indexOf('<', i);
                text(source.slice(i, j < 0 ? undefined : j));
                if (j < 0) break;
                i = j;
                continue;
            }
            if (source.startsWith('<!>', i)) {
                if (page.scripts) append(here, new Comment(''));
                i += 3;
                continue;
            }
            if (source.startsWith('<!--', i)) {
                const end = source.indexOf('-->', i + 4);
                if (end < 0) break;
                if (page.scripts && end - (i + 4) <= 1024)
                    append(here, new Comment(source.slice(i + 4, end)));
                i = end + 3;
                continue;
            }
            if (!/[a-z/!?]/i.test(source[i + 1] || '')) {
                text('<');
                i++;
                continue;
            }
            const end = tagEnd(source, i + 1);
            if (end < 0) {
                text(source.slice(i));
                break;
            }
            const open = i;
            const raw = source.slice(i + 1, end);
            i = end + 1;
            const start = /^(\/?)([a-z][\w:-]*)/i.exec(raw);
            if (!start) continue;
            const tag = start[2].toLowerCase();
            if (templates && (tag === 'html' || tag === 'head' || tag === 'body')) continue;
            if (start[1]) {
                if (!fragment && tag === 'head') {
                    beginBody();
                    continue;
                }
                for (let n = stack.length - 1; n > 0; n--) {
                    if (stack[n].localName === 'template' && tag !== 'template') break;
                    if (stack[n].localName === tag) {
                        if (tag === 'template') templates--;
                        stack.length = n;
                        here = stack.at(-1);
                        break;
                    }
                }
                continue;
            }
            if (!fragment && ['html', 'head', 'body'].includes(tag)) {
                const el = tag === 'html' ? owner.documentElement : owner[tag];
                readAttributes(el, raw.slice(start[0].length));
                if (tag !== 'html') {
                    stack.length = 1;
                    here = stack[0] = el;
                }
                continue;
            }
            if (tag === 'template' && stack.length >= LIMIT.depth) {
                if (!inactive) page.incomplete = true;
                break;
            }
            if (!fragment && here === owner.head && !headTags.has(tag)) beginBody();
            if (
                stack.length > 1 &&
                ((here.localName === tag && ['li', 'p', 'option'].includes(tag)) ||
                    (here.localName === 'p' &&
                        ['div', 'p', 'section', 'ul', 'ol', 'h1', 'h2', 'h3'].includes(tag)))
            ) {
                stack.pop();
                here = stack.at(-1);
            }
            here = tableParent(stack, tag, append, idLimit(maxNodes));
            const e = makeElement(tag);
            if (inactive) adoptTree(e, owner);
            if (tag === 'script' && (fragment || inactive || templates)) handledScripts.add(e);
            readAttributes(e, raw.slice(start[0].length));
            append(here, e);
            if (tag === 'svg') {
                if (!raw.trimEnd().endsWith('/')) {
                    const start = i;
                    i = vectorEnd(source, i);
                    if (page.scripts && !inactive && i - open <= 16384)
                        parseVectorTree(source, start, i, e, append, maxNodes);
                }
                if (i - open <= 122880) vectorSources.set(e, source.slice(open, i));
                continue;
            }
            tags.push(e);
            if (rawTags.has(tag) && (tag !== 'noscript' || page.scripts)) {
                const close = new RegExp('</' + tag + '\\s*>', 'ig');
                close.lastIndex = i;
                const endTag = close.exec(source);
                if (
                    tag === 'script' &&
                    !fragment &&
                    !inactive &&
                    !page.local &&
                    !handledScripts.has(e) &&
                    e.type.toLowerCase().includes('json')
                ) {
                    structuredData(e, source.slice(i, endTag ? endTag.index : undefined));
                }
                if (tag !== 'script' || page.scripts) {
                    const rawText = source.slice(i, endTag ? endTag.index : undefined);
                    const content = rawText.includes('\r') ? rawText.replace(/\r\n?/g, '\n') : rawText;
                    append(
                        e,
                        new Text(['title', 'textarea'].includes(tag) ? unescapeHTML(content) : content)
                    );
                }
                i = endTag ? close.lastIndex : source.length;
            } else if (
                !voidTags.has(tag) &&
                (tag === 'template' || !raw.endsWith('/')) &&
                stack.length < LIMIT.depth
            ) {
                if (tag === 'template') templates++;
                stack.push(e);
                here = e;
            }
        }

        if (!inactive && lastId >= idLimit(maxNodes) && i < source.length) page.incomplete = true;
        let declarative;
        for (const el of tags)
            if (el.localName === 'template') {
                el.content.childNodes = el.childNodes;
                el.childNodes = [];
                for (const child of el.content.childNodes) child.parentNode = el.content;
                if (!fragment && !inactive && el.shadowRootMode) (declarative ??= []).push(el);
            }
        if (declarative) for (const template of declarative) attachTemplate(template);
        if (!inactive) dirty();
        return tags;
    }
