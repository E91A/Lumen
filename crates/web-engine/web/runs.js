    function decorateInline(runs, begin, c) {
        const left = px(c.raw['padding-left'], c.font),
            right = px(c.raw['padding-right'], c.font);
        if (!left && !right && !c.background) return;
        let end = runs.length - 1;
        while (begin <= end && !runs[begin].text.trim()) begin++;
        while (end >= begin && !runs[end].text.trim()) end--;
        if (begin > end) return;
        if (left > 0) runs[begin].left = Math.min(255, (runs[begin].left || 0) + Math.round(left));
        if (right > 0) runs[end].right = Math.min(255, (runs[end].right || 0) + Math.round(right));
        const radius = c.background && cornerRadius(c.raw, c.font);
        if (c.background)
            for (let i = begin; i <= end; i++) {
                const item = runs[i];
                if (item.background || item.concealed || concealed(c)) continue;
                item.background = c.background;
                if (radius) item.radius = radius;
            }
    }

    function runsFor(root, base, initial = {}, embedded = false) {
        const runs = [];

        function push(text, c, action = {}) {
            if (text == null || text === '') return;
            let value = clean(text);
            if (!/^pre/.test(c.raw['white-space'])) value = value.replace(/\s+/g, ' ');
            else value = value.replace(/\t/g, '    ');
            if (c.raw['text-transform'] === 'uppercase') value = value.toUpperCase();
            if (c.raw['text-transform'] === 'lowercase') value = value.toLowerCase();
            if (!value) return;
            runs.push({
                text: value,
                concealed: concealed(c) || undefined,
                color: c.ink,
                font: c.fontIndex,
                spacing: c.raw['letter-spacing']
                    ? Math.round(clamp(px(c.raw['letter-spacing'], c.font), -4, 16) * 4) || undefined
                    : undefined,
                underline:
                    c.raw['text-decoration']?.includes('underline') ||
                    (!page.keepLinks && page.keyboard && action.node === focusTarget?._id) ||
                    undefined,
                ...action,
            });
        }

        const add = function appendInline(el, c, action, level) {
            if (level > LIMIT.depth) return;
            const tag = el.localName;
            if (tag === 'video') return;
            if (tag === 'br') {
                runs.push({ text: '\n', color: c.ink, font: c.fontIndex });
                return;
            }
            if (tag === 'img') {
                push(el.alt, c, action);
                return;
            }
            if (
                tag === 'summary' &&
                el.parentElement?.localName === 'details' &&
                c.raw['list-style-type'] !== 'none' &&
                c.raw.display !== 'none'
            )
                push(el.parentElement.open ? '▾ ' : '▸ ', c);
            if (tag === 'li' && c.raw.display === 'list-item' && c.raw['list-style-type'] !== 'none')
                push('•  ', c);
            if (tag === 'input' || tag === 'textarea') {
                const type = el.type.toLowerCase();
                if (type === 'submit' || type === 'button' || type === 'reset') {
                    push(
                        el.value || (type === 'submit' ? 'Submit' : type === 'reset' ? 'Reset' : ''),
                        c
                    );
                    return;
                }
                if (type === 'password') {
                    if (
                        !el.id ||
                        !document
                            .querySelectorAll('label')
                            .some(n => n._computed && n.htmlFor === el.id)
                    )
                        push('Password entry unavailable', c);
                    return;
                }
                if (type === 'checkbox' || type === 'radio') {
                    push(el.checked ? '[✓]' : '[  ]', c);
                    return;
                }
                const current = focusTarget === el && editable(el);
                if (el.value || current) push(el.value, c, action);
                else push(el.placeholder, { ...c, ink: 0xff79838d }, action);
                return;
            }
            if (tag === 'select') {
                push(selectLabel(el) || ' ', c, action);
                return;
            }
            const start = runs.length;
            for (const child of flatChildren(el)) {
                if (child.nodeType === 3) push(child.data, c, action);
                if (!child._computed || topLayers.has(child)) continue;
                const hit = target(child);
                appendInline(child, child._computed, hit.node ? hit : action, level + 1);
            }
            if ((level || embedded) && start < runs.length && c.raw.display === 'inline')
                decorateInline(runs, start, c);
        };
        if (root.nodeType === 3) push(root.data, base);
        else add(root, base, initial, 0);
        return runs;
    }
