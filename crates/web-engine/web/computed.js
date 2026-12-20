    let readRules = null;

    function reusableRules(depth) {
        if (!readRules || readRules.remaining < depth) {
            readRules = new WeakMap();
            readRules.remaining = 256;
        }
        readRules.remaining -= depth;
        readRules.previous = lastStyles;
        return readRules;
    }

    function readStyle(el) {
        refreshSheets();
        if (!pendingStyles && !page.stylesDirty && !page.statesDirty && rendered(el))
            return el._computed;
        const cache = el.isConnected ? (styleReads ??= new WeakMap()) : null;
        let current = null;
        const chain = [];
        for (let item = el; item && chain.length <= LIMIT.depth; item = flatParent(item)) {
            current = cache?.get(item) ?? null;
            if (current) break;
            chain.push(item);
        }
        const rules = cache && page.reduceStyles && chain.length ? reusableRules(chain.length) : null;
        const previous = page.rootFont;
        for (let i = chain.length - 1; i >= 0; i--) {
            current = compute(chain[i], current, rules);
            cache?.set(chain[i], current);
        }
        if (!cache) page.rootFont = previous;
        return current;
    }

    const computedOwners = new WeakMap();

    class ComputedStyle extends CSSStyleDeclaration {
        get [Symbol.toStringTag]() {
            return 'CSSStyleDeclaration';
        }

        getPropertyValue(name) {
            name = declarationName(name);
            const el = computedOwners.get(this);
            const c = readStyle(el);
            if (name === 'transform') return computedTransform(el, c);
            return name.startsWith('--') ? (customValue(c.vars, name) ?? '') : (c.raw[name] ?? '');
        }

        getPropertyPriority() {
            return '';
        }

        get length() {
            return Object.keys(readStyle(computedOwners.get(this)).raw).length;
        }

        item(index) {
            return Object.keys(readStyle(computedOwners.get(this)).raw)[index >>> 0] ?? '';
        }

        [Symbol.iterator]() {
            return Object.keys(readStyle(computedOwners.get(this)).raw)[Symbol.iterator]();
        }

        get cssText() {
            return '';
        }

        setProperty() {
            throw new DOMException('Computed style is read-only', 'NoModificationAllowedError');
        }

        removeProperty() {
            throw new DOMException('Computed style is read-only', 'NoModificationAllowedError');
        }
    }

    const readOnlyStyle = {
        get(target, key) {
            if (typeof key !== 'string' || key in target) return target[key];
            if (/^\d+$/.test(key)) return target.item(key);
            return target.getPropertyValue(propertyName(key));
        },
        has(target, key) {
            if (key in target) return true;
            return (
                typeof key === 'string' &&
                propertyName(key) in readStyle(computedOwners.get(target)).raw
            );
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
    };

    define('getComputedStyle', el => {
        if (!(el instanceof Element)) throw new TypeError('Expected an Element');
        const target = Object.create(ComputedStyle.prototype);
        const view = new Proxy(target, readOnlyStyle);
        computedOwners.set(target, el);
        computedOwners.set(view, el);
        return view;
    });
