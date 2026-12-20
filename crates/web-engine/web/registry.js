    const definitions = new Map();
    const definitionTypes = new WeakMap();
    const definedNodes = new WeakMap();
    const activeElements = new WeakSet();
    const awaitingNames = new Map();
    const excludedNames = new Set([
        'annotation-xml',
        'color-profile',
        'font-face',
        'font-face-src',
        'font-face-uri',
        'font-face-format',
        'font-face-name',
        'missing-glyph',
    ]);
    const htmlNamespace = 'http://www.w3.org/1999/xhtml';
    let customDepth = 0;
    let registering = false;

    function customName(name) {
        return (
            name.length <= 128 &&
            /^[a-z][a-z0-9._-]*-[a-z0-9._-]*$/.test(name) &&
            !excludedNames.has(name)
        );
    }

    function isDefined(el) {
        return !customName(el.localName) || el.namespaceURI !== htmlNamespace || !!definedNodes.get(el);
    }

    function customReaction(node, callback, ...args) {
        if (!callback || customDepth >= 32) return;
        customDepth++;
        try {
            Reflect.apply(callback, node, args);
        } catch {
            return;
        } finally {
            customDepth--;
        }
    }

    function customAttribute(node, name, oldValue) {
        const def = definedNodes.get(node);
        if (def?.observed.has(name))
            customReaction(
                node,
                def.attributeChangedCallback,
                name,
                oldValue,
                node.getAttribute(name),
                null
            );
    }

    function connectDefined(el) {
        const def = definedNodes.get(el);
        if (def && !activeElements.has(el) && el.isConnected) {
            activeElements.add(el);
            customReaction(el, def.connectedCallback);
        }
    }

    function upgradeElement(el) {
        const def = definitions.get(el.localName);
        if (!def || el.namespaceURI !== htmlNamespace || nodeDocument(el) !== document) return el;
        if (!definedNodes.has(el)) {
            if (customDepth >= 32) throw new RangeError('Custom element nesting limit');
            const attrs = def.observed.size
                ? Object.entries(el._attributes).filter(([name]) => def.observed.has(name))
                : [];
            const previous = def.frame;
            def.frame = { element: el, constructed: false };
            definedNodes.set(el, null);
            customDepth++;
            try {
                Object.setPrototypeOf(el, def.type.prototype);
                if (Reflect.construct(def.type, []) !== el || !def.frame.constructed)
                    throw new TypeError('Invalid element construction');
                definedNodes.set(el, def);
            } catch {
                attempt(() => Object.setPrototypeOf(el, HTMLElement.prototype));
                return el;
            } finally {
                def.frame = previous;
                customDepth--;
            }
            for (const [name, value] of attrs)
                customReaction(el, def.attributeChangedCallback, name, null, value, null);
            if (el.isConnected) invalidateStyle();
        }
        connectDefined(el);
        return el;
    }

    function customSubtree(root, match, visit) {
        const list = [];
        const collect = node => {
            if (node.nodeType === 1 && match(node)) list.push(node);
        };
        collect(root);
        walkTree(root, collect);
        for (const node of list) visit(node);
    }

    function disconnectElements(root) {
        customSubtree(
            root,
            node => activeElements.has(node),
            node => {
                if (!node.isConnected && activeElements.delete(node))
                    customReaction(node, definedNodes.get(node).disconnectedCallback);
            }
        );
    }

    function describeElement(type, name) {
        const def = { type, name, observed: new Set(), frame: null };
        const prototype = type.prototype;
        if (!prototype || typeof prototype !== 'object')
            throw new TypeError('Expected element prototype');
        for (const key of [
            'connectedCallback',
            'disconnectedCallback',
            'attributeChangedCallback',
            'adoptedCallback',
        ]) {
            const fn = prototype[key];
            if (fn !== undefined && typeof fn !== 'function') throw new TypeError('Expected callback');
            def[key] = fn;
        }
        if (def.attributeChangedCallback) {
            const attributes = type.observedAttributes;
            if (attributes !== undefined) {
                let count = 0;
                for (const name of attributes) {
                    if (++count > 64) throw new RangeError('Observed attribute limit');
                    def.observed.add(String(name));
                }
            }
        }
        return def;
    }

    class CustomElementRegistry {
        constructor(token) {
            if (token !== definitions) throw new TypeError('Illegal constructor');
        }

        define(name, type, options) {
            name = String(name);
            if (typeof type !== 'function') throw new TypeError('Expected element constructor');
            if (!customName(name)) throw new DOMException('Invalid custom element name', 'SyntaxError');
            if (
                registering ||
                definitions.has(name) ||
                definitionTypes.has(type) ||
                options?.extends !== undefined
            )
                throw new DOMException(
                    'Unsupported or duplicate element definition',
                    'NotSupportedError'
                );
            if (definitions.size >= 128) throw new RangeError('Custom element limit');
            let def;
            registering = true;
            try {
                def = describeElement(type, name);
            } finally {
                registering = false;
            }
            definitions.set(name, def);
            definitionTypes.set(type, def);
            customSubtree(document, node => node.localName === name, upgradeElement);
            const pending = awaitingNames.get(name);
            if (pending) {
                awaitingNames.delete(name);
                pending.resolve(type);
            }
        }

        get(name) {
            return definitions.get(String(name))?.type;
        }

        getName(type) {
            if (typeof type !== 'function') throw new TypeError('Expected element constructor');
            return definitionTypes.get(type)?.name ?? null;
        }

        whenDefined(name) {
            name = String(name);
            if (!customName(name))
                return Promise.reject(new DOMException('Invalid custom element name', 'SyntaxError'));
            const type = definitions.get(name)?.type;
            if (type) return Promise.resolve(type);
            const pending = awaitingNames.get(name);
            if (pending) return pending.promise;
            if (awaitingNames.size >= 128)
                return Promise.reject(new RangeError('Pending definition limit'));
            let resolve;
            const promise = new Promise(done => {
                resolve = done;
            });
            awaitingNames.set(name, { promise, resolve });
            return promise;
        }

        upgrade(root) {
            if (!(root instanceof Node)) throw new TypeError('Expected node');
            if (definitions.size && nodeDocument(root) === document)
                customSubtree(root, node => definitions.has(node.localName), upgradeElement);
        }
    }

    const registry = new CustomElementRegistry(definitions);
    define('CustomElementRegistry', CustomElementRegistry);
    define('customElements', registry);
