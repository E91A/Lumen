    const reusableSelectors = new Map();
    let selectorLength = 0;

    function stylesheetSelectors(selector, parts) {
        if (!page.reduceStyles || selector.length > 256) return selectors(selector, 0, parts);
        const saved = reusableSelectors.get(selector);
        if (saved) return saved;
        const result = selectors(selector, 0, parts);
        if (reusableSelectors.size < 320 && selectorLength + selector.length <= 12288) {
            selectorLength += selector.length;
            reusableSelectors.set(selector, result);
        }
        return result;
    }

    const reusableBlocks = new Map();
    let cachedStyleLength = 0;
    let nextStyleBlock = 0;

    function declarationBlock(text, base) {
        const reusable = page.reduceStyles && text.length <= 12288;
        let known = reusable ? reusableBlocks.get(base) : null;
        const saved = known?.get(text);
        if (saved) return saved;
        const block = [];
        block.source = text;
        if (base) block.base = base;
        block.id = 0;
        if (reusable && nextStyleBlock < 768 && cachedStyleLength + text.length <= 64 * 1024) {
            block.id = ++nextStyleBlock;
            cachedStyleLength += text.length;
            if (!known) reusableBlocks.set(base, (known = new Map()));
            known.set(text, block);
        }
        return block;
    }

    function entryKey(entry) {
        const id = entry.declarations.id;
        return id ? id + '/' + entry.rule.weight : entry.order;
    }

    function sameRegisteredProperties(previous) {
        if (previous.size !== propertyRules.size) return false;
        for (const [key, a] of previous) {
            const b = propertyRules.get(key);
            if (!b || a.inherits !== b.inherits || a.initial !== b.initial) return false;
        }
        return true;
    }
