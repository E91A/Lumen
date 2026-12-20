    function styleKeys(el, add) {
        add(el.localName);
        if (el.id) add('#' + el.id);
        if (el.className) for (const name of classesOf(el)) add('.' + name);
        for (const name in el._attributes) add('[' + name + ']');
    }

    let candidates;
    const pendingAttributes = new Map();

    function recordData(el, name) {
        if (name.length > 64) return;
        let values = candidates.data.get(name);
        if (values === null) return;
        if (!values) {
            if (candidates.data.size >= 96) return;
            candidates.data.set(name, (values = new Set()));
        }
        const value = el.getAttribute(name);
        if (typeof value !== 'string' || value.length > 96 || values.size >= 8)
            candidates.data.set(name, null);
        else values.add(value);
    }

    function inactiveData(rule) {
        if (!rule.parts) return false;
        for (const part of rule.parts) {
            if (!part.required) continue;
            for (const [name, value] of part.required) {
                const known = candidates.data.get(name);
                if (known && !known.has(value)) {
                    pendingAttributes.set(name, known);
                    return true;
                }
            }
        }
        return false;
    }

    function activateData(el, name) {
        const previous = pendingAttributes.get(name);
        if (previous && !previous.has(el.getAttribute(name))) {
            styleKeysChanged();
            invalidateSheets();
        }
    }

    function indexCandidate(el, key) {
        if (page.reduceStyles) {
            if (key[0] === '[') {
                if (key.startsWith('[data-')) recordData(el, key.slice(1, -1));
                return;
            }
            if (candidates.map.size < 4096) candidates.map.set(key, null);
            else candidates.capped = true;
            return;
        }
        const found = candidates.map.get(key);
        if (found === null) return;
        if (found) {
            if (found.length === 6) candidates.map.set(key, null);
            else found.push(el);
        } else if (candidates.map.size < 4096) candidates.map.set(key, [el]);
        else candidates.capped = true;
    }

    function canMatch(rule) {
        if (page.reduceStyles && candidates && inactiveData(rule)) return false;
        if (
            !candidates ||
            rule.dynamic ||
            rule.index === '*' ||
            (page.reduceStyles && rule.index[0] === '[')
        )
            return true;
        const list = candidates.map.get(rule.index);
        if (list === undefined) return candidates.capped;
        if (!list || !rule.parts) return true;
        return list.some(el => matches(el, rule));
    }

    function rememberKey(key, attribute = false) {
        const { map, attributes } = candidates;
        const keys = attribute ? attributes : map;
        if (keys.has(key)) return true;
        if (
            key.length > 97 ||
            /[^\x20-\x7e]/.test(key) ||
            candidates.growth + key.length >= 2048 ||
            attributes.size >= 512 ||
            map.size + attributes.size >= 4095 ||
            staticNames.length + key.length >= 45000
        )
            return false;
        if (attribute) attributes.add(key);
        else map.set(key, null);
        candidates.growth += key.length + 1;
        staticNames += '\n' + key;
        page.checkKeys = true;
        return true;
    }

    function rememberAttribute(el, name) {
        if (!rememberKey('@' + name, true)) return false;
        if (name.startsWith('data-')) recordData(el, name);
        return true;
    }

    function extendKeys(el, name) {
        if (!rememberKey(el.localName)) return false;
        if ((!name || name === 'id') && el.id && !rememberKey('#' + el.id)) return false;
        if ((!name || name === 'class') && el.className)
            for (const token of classesOf(el)) if (!rememberKey('.' + token)) return false;
        if (name) return rememberAttribute(el, name);
        for (const key in el._attributes) if (!rememberAttribute(el, key)) return false;
        return true;
    }

    function styleKeysChanged(el = null, name = null) {
        if (
            staticNames !== undefined &&
            el &&
            page.reduceStyles &&
            candidates?.attributes &&
            !candidates.capped &&
            extendKeys(el, name)
        )
            return;
        staticNames = undefined;
        if (retainedCSS || page.reduceStyles) page.checkKeys = true;
    }

    let staticNames;

    function pageKeys() {
        if (staticNames !== undefined) return staticNames;
        const names = new Set();
        const attributes =
            page.scripts && !page.reduceStyles
                ? null
                : new Set(['@', '@open', '@checked', '@value', '@disabled', '@selected', '@style']);
        if (attributes)
            candidates = {
                map: new Map(),
                capped: false,
                growth: 0,
                data: page.reduceStyles ? new Map() : null,
            };
        walkTree(document, el => {
            if (el.nodeType !== 1) return;
            if (attributes) {
                if (page.reduceStyles && !shadowCount) indexBodyTag(el);
                styleKeys(el, key => {
                    indexCandidate(el, key);
                    if (key[0] !== '[') names.add(key);
                });
            } else {
                names.add(el.localName);
                if (el.id) names.add('#' + el.id);
                if (el.className) for (const name of classesOf(el)) names.add('.' + name);
            }
            if (attributes && attributes.size <= 512) {
                for (const name in el._attributes) {
                    if (name.length <= 96) attributes.add('@' + name);
                    if (attributes.size > 512) break;
                }
            }
        });
        staticNames = [...names].join('\n');
        if (attributes && attributes.size <= 512 && names.size + attributes.size < 4096) {
            const extra = [...attributes].join('\n');
            if (extra.length + staticNames.length < 45000) {
                staticNames += '\n' + extra;
                if (page.reduceStyles) candidates.attributes = attributes;
            }
        }
        return staticNames;
    }
