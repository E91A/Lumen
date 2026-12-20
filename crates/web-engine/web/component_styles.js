    function sheetList(input) {
        const list = [];
        for (const sheet of input) {
            if (list.length >= 24 || !(sheet instanceof CSSStyleSheet) || sheet.ownerNode)
                throw new TypeError('Expected constructed stylesheets');
            list.push(sheet);
        }
        return list;
    }

    function scopeSelector(scope, raw) {
        if (raw.length > 384) return null;
        const slotted = /^::slotted\(([^()]+)\)$/.exec(raw);
        if (slotted) return { bucket: scope.slotRules, source: slotted[1] };
        if (!/^:host\b/i.test(raw)) return { bucket: scope.rules, source: raw };
        const tokens = splitOutside(raw, /\s/, true);
        const first = /^:host(?:\((.+)\))?$/i.exec(tokens[0]);
        if (!first) return null;
        const source = first[1] || '*';
        const guard = compound(source, 0);
        if (!guard) return null;
        if (tokens.length === 1) return { bucket: scope.hostRules, source };
        const direct = tokens[1] === '>';
        const start = direct ? 2 : 1;
        if (!tokens[start] || ['>', '+', '~'].includes(tokens[start])) return null;
        return { bucket: scope.rules, source: tokens.slice(start).join(' '), guard, direct };
    }

    function constrainToHost(rule, guard, direct) {
        const first = rule.parts[0];
        const test = first.ok;
        first.ok = (el, scope, memo) => {
            if (!test(el, scope, memo)) return false;
            const root = direct ? el.parentNode : treeRoot(el);
            const owner = shadowByRoot.get(root);
            return !!owner && guard.ok(owner.host);
        };
        rule.weight += 100 + guard.weight;
        rule.dynamic = 2;
    }

    function scopedRules(group, selector, declarations, media, parts) {
        const scope = group.scope;
        for (const raw of splitOutside(selector, ',').slice(0, 32)) {
            const match = scopeSelector(scope, raw);
            if (!match) continue;
            const { bucket, source, guard, direct } = match;
            for (const rule of selectors(source, 0, parts)) {
                if (styles.length >= LIMIT.styles || group.count >= 192) {
                    page.incomplete = true;
                    return;
                }
                if (guard) constrainToHost(rule, guard, direct);
                const entry = { rule, declarations, media, order: styleOrder++ };
                styles.push(entry);
                bucket.push(entry);
                group.count++;
            }
        }
    }

    function refreshComponents() {
        const compiled = new Map();
        const parts = new Map();
        let retained = 0;
        walkTree(document, node => {
            const scope = shadowByRoot.get(node);
            if (!scope) return;
            scope.rules = [];
            scope.hostRules = [];
            scope.slotRules = [];
            const group = { scope, count: 0 };

            function add(sheet, media) {
                if (!sheet || sheet.disabled || group.count >= 192 || styles.length >= LIMIT.styles)
                    return;
                const text = sheet._source();
                if (text.length > 64 * 1024) {
                    page.incomplete = true;
                    return;
                }
                const share = !media && !sheet.href;
                const cached = share && compiled.get(text);
                if (
                    cached &&
                    group.count + cached.entries.length <= 192 &&
                    styles.length + cached.entries.length <= LIMIT.styles
                ) {
                    styles.push(...cached.entries);
                    scope.rules.push(...cached.rules);
                    scope.hostRules.push(...cached.hostRules);
                    scope.slotRules.push(...cached.slotRules);
                    group.count += cached.entries.length;
                    return;
                }
                const start = styles.length;
                const local = scope.rules.length;
                const host = scope.hostRules.length;
                const slotted = scope.slotRules.length;
                addStyle(text, media ? [media] : [], 0, sheet.href, parts, group);
                if (
                    share &&
                    !cached &&
                    group.count < 192 &&
                    styles.length < LIMIT.styles &&
                    compiled.size < 32 &&
                    retained + text.length <= 128 * 1024
                ) {
                    compiled.set(text, {
                        entries: styles.slice(start),
                        rules: scope.rules.slice(local),
                        hostRules: scope.hostRules.slice(host),
                        slotRules: scope.slotRules.slice(slotted),
                    });
                    retained += text.length;
                }
            }

            for (const el of node.querySelectorAll('style,link')) {
                if (el.disabled || (el.localName === 'style' && !page.inlineStyle)) continue;
                add(sheets.get(el), el.media);
            }
            if (page.inlineStyle) for (const sheet of scope.sheets) add(sheet);
        });
    }

    function componentStyles(element) {
        const owner = shadowByRoot.get(treeRoot(element));
        const host = shadowByRoot.get(shadowByHost.get(element));
        const slot = nodeSlot.get(element);
        const outer = owner ? owner.rules : applicable(element);
        if (!host?.hostRules.length && !slot) return outer;
        const assigned = slot ? shadowByRoot.get(treeRoot(slot)) : null;
        return [...(host?.hostRules || []), ...(assigned?.slotRules || []), ...outer];
    }
