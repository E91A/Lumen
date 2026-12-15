    function readStyle(el) {
        refreshSheets();
        if (!page.stylesDirty && !page.statesDirty && rendered(el)) return el._computed;
        const cache = el.isConnected ? (styleReads ??= new WeakMap()) : null;
        let current = null;
        const chain = [];
        for (let item = el; item && chain.length <= LIMIT.depth; item = item.parentElement) {
            current = cache?.get(item) ?? null;
            if (current) break;
            chain.push(item);
        }
        const previous = page.rootFont;
        for (let i = chain.length - 1; i >= 0; i--) {
            current = compute(chain[i], current);
            cache?.set(chain[i], current);
        }
        if (!cache) page.rootFont = previous;
        return current;
    }

    define('getComputedStyle', el => {
        if (!(el instanceof Element)) throw new TypeError('Expected an Element');

        function getPropertyValue(name) {
            name = String(name);
            const c = readStyle(el);
            return name.startsWith('--')
                ? (customValue(c.vars, name) ?? '')
                : (c.raw[name.toLowerCase()] ?? '');
        }

        const properties = () => Object.keys(readStyle(el).raw);
        const item = index => properties()[Number(index) >>> 0] ?? '';
        return new Proxy(Object.create(null), {
            get(t, k) {
                if (k === Symbol.toStringTag) return 'CSSStyleDeclaration';
                if (k === Symbol.iterator) return () => properties()[Symbol.iterator]();
                if (typeof k !== 'string') return undefined;
                if (k === 'getPropertyValue') return getPropertyValue;
                if (k === 'item') return item;
                if (k === 'length') return properties().length;
                if (k === 'cssText') return '';
                if (/^\d+$/.test(k)) return item(k);
                return getPropertyValue(propertyName(k));
            },
            has(t, k) {
                if (typeof k !== 'string') return false;
                if (['length', 'cssText', 'getPropertyValue', 'item'].includes(k)) return true;
                return propertyName(k) in readStyle(el).raw;
            },
            set() {
                return false;
            },
            defineProperty() {
                return false;
            },
            setPrototypeOf() {
                return false;
            },
            deleteProperty() {
                return false;
            },
        });
    });
