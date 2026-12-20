    const inheritedProperty = Symbol('inherited');
    const resetProperty = Symbol('reset');
    const propertyRules = new Map();
    const noProperties = Object.freeze([]);

    function registerPropertyRule(selector, body) {
        const match = /^@property\s+(--[\w-]{1,94})$/i.exec(selector);
        if (!match || body.length > 1024) return;
        const name = match[1];
        if (propertyRules.size >= 128 && !propertyRules.has(name)) return;
        const rule = Object.create(null);
        parseDeclarations(body, (key, value) => (rule[key] = value));
        if (!/^(['"])\*\1$/.test(rule.syntax) || !/^(?:true|false)$/i.test(rule.inherits)) return;
        const initial = rule['initial-value'] ?? null;
        if (initial && /(?:url|var|env|attr)\s*\(|!\s*important/i.test(initial)) return;
        propertyRules.set(name, { initial, inherits: /^true$/i.test(rule.inherits) });
    }

    function propertyValue(value) {
        const index = value.lastIndexOf('!');
        return index >= 0 && /^!\s*important\s*$/i.test(value.slice(index))
            ? value.slice(0, index).trimEnd()
            : value;
    }

    function addProperty(block, key, token) {
        if (!key.startsWith('--')) {
            block.push(key, token);
            return;
        }
        const custom = (block.custom ??= Object.create(null));
        const value = propertyValue(token);
        const priority = value === token ? 0 : 5000000;
        if ((custom[key]?.priority ?? 0) > priority) return;
        let literal = value;
        if (/^inherit$/i.test(value)) literal = inheritedProperty;
        else if (/^unset$/i.test(value)) literal = resetProperty;
        else if (/^initial$/i.test(value)) literal = null;
        custom[key] = { priority, literal };
    }

    function inlineProperties(values) {
        const block = [];
        for (const key in values) addProperty(block, key, values[key]);
        return block;
    }

    function customScope(parent, matched, inline) {
        let layers = null;
        for (const { rule, declarations } of matched) {
            if (declarations.source !== undefined) {
                parseDeclarations(declarations.source, (key, value) =>
                    addProperty(declarations, key, value)
                );
                declarations.source = undefined;
            }
            if (declarations.custom)
                (layers ??= []).push({ weight: rule.weight, properties: declarations.custom });
        }
        if (inline?.custom) (layers ??= []).push({ weight: 2000000, properties: inline.custom });
        if (layers) return { parent, layers };
        if (propertyRules.size && parent?.layers.length) return { parent, layers: noProperties };
        return parent;
    }

    let layerCache = new WeakMap();
    let layerEntries = 0;

    function cascadedValue(scope, name) {
        const layers = scope.layers;
        let values = layerCache.get(scope);
        if (values) {
            const cached = values[name];
            if (cached !== undefined) return cached;
        }
        let best = -1;
        let value = resetProperty;
        for (let i = 0; i < layers.length; i++) {
            const layer = layers[i];
            const record = layer.properties[name];
            if (!record) continue;
            const score = layer.weight + record.priority;
            if (score >= best) {
                best = score;
                value = record.literal;
            }
        }
        if (name.length <= 96) {
            if (layerEntries >= 1024) {
                layerCache = new WeakMap();
                layerEntries = 0;
                values = null;
            }
            if (!values) layerCache.set(scope, (values = Object.create(null)));
            values[name] = value;
            layerEntries++;
        }
        return value;
    }

    function customValue(scope, name, state, depth = 0) {
        const rule = propertyRules.get(name);
        const initial = rule?.initial ?? null;
        for (let i = 0; scope && i <= LIMIT.depth; scope = scope.parent, i++) {
            const layers = scope.layers;
            if (layers.length) {
                const value =
                    layers.length === 1
                        ? layers[0].properties[name]?.literal
                        : cascadedValue(scope, name);
                if (value === inheritedProperty) continue;
                if (value !== undefined && value !== resetProperty) {
                    if (value === null) return initial;
                    if (!value.includes('var(')) return value;
                    return resolveProperty(scope, name, value, state, depth) ?? initial;
                }
            }
            if (rule && !rule.inherits) return initial;
        }
        return initial;
    }
