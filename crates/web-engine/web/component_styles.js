    function sheetList(input) {
        const list = [];
        for (const sheet of input) {
            if (list.length >= 24 || !(sheet instanceof CSSStyleSheet) || sheet.ownerNode)
                throw new TypeError('Expected constructed stylesheets');
            list.push(sheet);
        }
        return list;
    }

    function scopedRules(group, selector, declarations, media, parts) {
        const scope = group.scope;
        for (const raw of splitOutside(selector, /,/).slice(0, 32)) {
            const host = /^:host(?:\(([^()]+)\))?$/.exec(raw);
            const slotted = /^::slotted\(([^()]+)\)$/.exec(raw);
            const bucket = host ? scope.hostRules : slotted ? scope.slotRules : scope.rules;
            const source = host ? host[1] || '*' : slotted ? slotted[1] : raw;
            for (const rule of selectors(source, 0, parts)) {
                if (styles.length >= LIMIT.styles || group.count >= 192) {
                    page.incomplete = true;
                    return;
                }
                const entry = { rule, declarations, media, order: styleOrder++ };
                styles.push(entry);
                bucket.push(entry);
                group.count++;
            }
        }
    }

    function refreshComponents() {
        walkTree(document, node => {
            const scope = shadowByRoot.get(node);
            if (!scope) return;
            scope.rules = [];
            scope.hostRules = [];
            scope.slotRules = [];
            const group = { scope, count: 0 };
            const parts = new Map();

            function add(sheet, media) {
                if (!sheet || sheet.disabled || group.count >= 192 || styles.length >= LIMIT.styles)
                    return;
                const text = sheet._source();
                if (text.length > 64 * 1024) {
                    page.incomplete = true;
                    return;
                }
                addStyle(text, media ? [media] : [], 0, sheet.href, parts, group);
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
