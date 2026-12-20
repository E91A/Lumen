    function cssBlockEnd(text, start) {
        const first = text.indexOf('}', start + 1);
        if (first < 0 || !/[\\{"']/.test(text.slice(start + 1, first))) return first;
        const tokens = /[\\{}'"]/g;
        tokens.lastIndex = start + 1;
        let braces = 1,
            quote = '';
        for (let match; (match = scanTokens(tokens, text)); ) {
            const c = match[0];
            if (c === '\\') tokens.lastIndex++;
            else if (quote) {
                if (c === quote) quote = '';
            } else if (c === '"' || c === "'") quote = c;
            else if (c === '{') braces++;
            else if (!--braces) return match.index;
        }
        return -1;
    }

    function relativeSelector(parent, child, limits) {
        if (parent.length > 2048 || child.length > 2048) {
            page.incomplete = true;
            return '';
        }
        const parents = splitOutside(parent, ',');
        const children = splitOutside(child, ',');
        if (!parents.length || !children.length) return '';
        if (parents.length > 32 || children.length > 32) {
            page.incomplete = true;
            return '';
        }
        const anchor = parents.length === 1 ? parents[0] : ':is(' + parents.join(',') + ')';
        const result = [];
        for (const entry of children) {
            if (entry.indexOf('&', 1) !== -1 || /^&[\w-]/.test(entry)) continue;
            const source = entry.startsWith('&') ? anchor + entry.slice(1) : anchor + ' ' + entry;
            if (source.length > 384 || source.length > limits.characters) {
                page.incomplete = true;
                break;
            }
            limits.characters -= source.length;
            result.push(source);
        }
        return result.join(',');
    }

    function nestedStyles(selector, text, outer, base, parts, group, level = 0) {
        const limits = (parts.nesting ??= { blocks: 384, characters: 65536 });
        let start = 0,
            tail = 0,
            depth = 0,
            quote = '';
        for (let i = 0; i < text.length; i++) {
            const c = text[i];
            if (c === '\\') {
                i++;
                continue;
            }
            if (quote) {
                if (c === quote) quote = '';
                continue;
            }
            if (c === '"' || c === "'") quote = c;
            else if (c === '(' || c === '[') depth++;
            else if (c === ')' || c === ']') depth = Math.max(0, depth - 1);
            else if (!depth && c === ';') tail = i + 1;
            else if (!depth && c === '{') {
                if (tail > start)
                    addDeclarations(selector, text.slice(start, tail), outer, base, parts, group);
                if (limits.blocks <= 0 || styles.length >= LIMIT.styles) {
                    page.incomplete = true;
                    return;
                }
                limits.blocks--;
                const end = cssBlockEnd(text, i);
                if (end < 0) return;
                const name = text.slice(tail, i).trim();
                const value = text.slice(i + 1, end);
                i = end;
                start = tail = end + 1;
                if (level >= 4) {
                    page.incomplete = true;
                    continue;
                }
                let child = selector,
                    media = outer;
                if (/^@media\b/i.test(name)) media = [...outer, name.slice(6).trim()];
                else if (/^@container\b/i.test(name)) media = [...outer, containerQuery(name)];
                else if (/^@supports\b/i.test(name)) {
                    if (!supported(name.slice(9))) continue;
                } else if (!/^@layer\b/i.test(name)) {
                    if (!name || name[0] === '@' || name.startsWith('--')) continue;
                    child = relativeSelector(selector, name, limits);
                }
                if (!child) continue;
                if (value.includes('{'))
                    nestedStyles(child, value, media, base, parts, group, level + 1);
                else addDeclarations(child, value, media, base, parts, group);
            }
        }
        if (start < text.length)
            addDeclarations(selector, text.slice(start), outer, base, parts, group);
    }
