    function containerQuery(rule) {
        const parts = /^(?:(-?[\w-]+)\s+)?(\(.+\))$/.exec(rule.slice(10).trim());
        if (!parts || parts[2].length > 512) return {};
        const conditions = parts[2].toLowerCase().split(/\s+and\s+/);
        if (conditions.length > 8 || conditions.some(q => !q.startsWith('(') || !q.endsWith(')')))
            return {};
        return {
            name: parts[1] || '',
            tests: conditions.map(q =>
                q
                    .slice(1, -1)
                    .trim()
                    .replace(/\binline-size\b/g, 'width')
            ),
        };
    }

    function contentWidth(el) {
        const chain = [];
        for (let e = el; e?._computed && chain.length <= LIMIT.depth; e = flatParent(e))
            chain.push(e._computed);
        let width = page.width;
        for (let i = chain.length - 1; i >= 0; i--) {
            const { raw, font } = chain[i];
            const value = key => unit(raw[key], font, width);
            const edges = (value('padding-left') || 0) + (value('padding-right') || 0);
            const margins = (value('margin-left') || 0) + (value('margin-right') || 0);
            const borderBox = raw['box-sizing'] === 'border-box';
            const size = value('width') ?? width - margins - (borderBox ? 0 : edges);
            const limit = Math.min(size, value('max-width') ?? Infinity);
            width = Math.max(0, Math.max(value('min-width') ?? 0, limit) - (borderBox ? edges : 0));
        }
        return width;
    }

    function containerMatches(el, query) {
        if (!query.tests) return false;
        let ancestor = flatParent(el);
        for (
            let depth = 0;
            ancestor && depth <= LIMIT.depth;
            depth++, ancestor = flatParent(ancestor)
        ) {
            const style = ancestor._computed;
            if (!style) continue;
            const raw = style.raw;
            const type = raw['container-type'];
            if (type !== 'size' && type !== 'inline-size') continue;
            if (query.name && !raw['container-name']?.split(/\s+/).includes(query.name)) continue;
            const width = contentWidth(ancestor);
            return query.tests.every(test => mediaFeature(test, { width }));
        }
        return false;
    }
