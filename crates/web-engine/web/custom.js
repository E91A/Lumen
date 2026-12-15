    const inheritedProperty = Symbol('inherited');

    function propertyValue(value) {
        const index = value.lastIndexOf('!');
        return index >= 0 && /^!important\s*$/i.test(value.slice(index))
            ? value.slice(0, index).trimEnd()
            : value;
    }

    function splitProperties(declarations) {
        let custom = null,
            kept = 0;
        for (const pair of declarations) {
            const [key, token] = pair;
            if (!key.startsWith('--')) {
                declarations[kept++] = pair;
                continue;
            }
            custom ??= Object.create(null);
            const value = propertyValue(token);
            const priority = value === token ? 0 : 5000000;
            if ((custom[key]?.priority ?? 0) > priority) continue;
            const literal = /^(inherit|unset)$/i.test(value)
                ? inheritedProperty
                : /^initial$/i.test(value)
                  ? null
                  : value;
            custom[key] = { priority, literal };
        }
        declarations.length = kept;
        declarations.custom = custom;
        return custom;
    }

    function customScope(parent, matched, inline) {
        let layers = null;
        for (const { rule, declarations } of matched) {
            if (declarations.source !== undefined) {
                parseDeclarations(declarations.source, declarations);
                declarations.source = undefined;
                splitProperties(declarations);
            }
            if (declarations.custom)
                (layers ??= []).push({ weight: rule.weight, properties: declarations.custom });
        }
        if (inline && splitProperties(inline))
            (layers ??= []).push({ weight: 2000000, properties: inline.custom });
        return layers ? { parent, layers } : parent;
    }

    function customValue(scope, name) {
        for (let depth = 0; scope && depth <= LIMIT.depth; scope = scope.parent, depth++) {
            let best = -1,
                value;
            for (const { weight, properties } of scope.layers) {
                const record = properties[name];
                if (record && weight + record.priority >= best) {
                    best = weight + record.priority;
                    value = record.literal;
                }
            }
            if (best >= 0 && value !== inheritedProperty) return value;
        }
        return null;
    }
