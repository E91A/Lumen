    const skipDescendants = Symbol();
    let queryBody = null;
    const bodyQueries = new Map();
    let queryNodes = 0;
    let queryTags = null;

    function indexBodyTag(el) {
        if (el === document.body) {
            clearQueries();
            queryBody = el;
            queryTags = new Set();
        } else if (queryTags) {
            if (queryTags.size < 256) queryTags.add(el.localName);
            else queryTags = null;
        }
    }

    function clearQueries() {
        queryBody = queryTags = null;
        bodyQueries.clear();
        queryNodes = 0;
    }

    function queryMutation(target, type, name, added, removed) {
        if (type === 'attributes') {
            if (!bodyQueries.size) return;
            const key = '[' + name + ']';
            if (!bodyQueries.has(key) || !queryBody.contains(target)) return;
            queryNodes -= bodyQueries.get(key)?.length || 0;
            bodyQueries.delete(key);
            return;
        }
        if (
            type !== 'childList' ||
            !(added.some(n => n.nodeType === 1) || removed.some(n => n.nodeType === 1))
        )
            return;
        if (!queryBody.contains(target)) {
            if (removed.some(n => n.contains(queryBody))) clearQueries();
            return;
        }
        bodyQueries.clear();
        queryNodes = 0;
        if (!queryTags) return;
        for (const n of added) {
            if (n.nodeType !== 1) continue;
            indexBodyTag(n);
            if (n.childNodes.length && queryTags)
                walk(n, child => {
                    if (child.nodeType === 1) indexBodyTag(child);
                });
        }
    }

    function queryCandidates(body, key) {
        if (body !== queryBody) {
            clearQueries();
            queryBody = body;
        }
        if (bodyQueries.has(key)) return bodyQueries.get(key);
        if (bodyQueries.size === 32 || queryNodes >= 512) return null;
        const attribute = key[0] === '[' ? key.slice(1, -1) : null;
        const nodes = [];
        const limit = Math.min(256, 512 - queryNodes);
        const overflow = walk(body, n => {
            if (n.nodeType !== 1 || !(attribute ? n.hasAttribute(attribute) : n.localName === key))
                return;
            if (nodes.length === limit) return false;
            nodes.push(n);
        });
        if (overflow) {
            bodyQueries.set(key, null);
            return null;
        }
        queryNodes += nodes.length;
        bodyQueries.set(key, nodes);
        return nodes;
    }

    function queryTree(root, compiled, visit) {
        if (root !== document || !page.parsed || !page.reduceStyles) return walk(root, visit);
        const body = document.body;
        if (
            queryTags &&
            queryBody === body &&
            compiled.every(rule => /^[a-z]/.test(rule.index) && !queryTags.has(rule.index))
        )
            return walk(root, el => {
                if (visit(el) === false) return false;
                if (el === body) return skipDescendants;
            });
        const key = compiled.length === 1 ? compiled[0].index : null;
        if (!key || key.length > 96 || !/^(?:[a-z][\w-]*|\[[\w:-]+\])$/.test(key))
            return walk(root, visit);
        let found = null;
        const first = walk(root, el => {
            if (visit(el) === false) return false;
            if (el !== body) return;
            const list = queryCandidates(body, key);
            if (!list) return;
            for (const candidate of list)
                if (visit(candidate) === false) {
                    found = candidate;
                    return false;
                }
            return skipDescendants;
        });
        return found || first;
    }
