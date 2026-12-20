    const declarationOwners = new WeakMap();

    function declarationName(name) {
        name = String(name);
        return name.startsWith('--') ? name : name.toLowerCase();
    }

    function parseInline(source) {
        const values = Object.create(null);
        parseDeclarations(String(source), (name, value) => {
            const previous = values[name];
            if (previous && propertyValue(previous) !== previous && propertyValue(value) === value)
                return;
            values[name] = value;
        });
        return values;
    }

    function serializeInline(values) {
        if (!values) return '';
        let text = '';
        for (const key in values) {
            if (text) text += ' ';
            text += key + ': ' + values[key] + ';';
        }
        return text;
    }

    function styleChanged(element) {
        const old = element._attributes.style ?? null;
        const next = serializeInline(element._inline);
        if (next === old) return;
        storeAttribute(element, 'style', next);
        mutation(element, 'attributes', 'style', old);
    }

    class CSSStyleDeclaration {
        constructor() {
            throw new TypeError('Illegal constructor');
        }

        get length() {
            return Object.keys(declarationOwners.get(this)._inline ?? emptyAttributes).length;
        }

        item(index) {
            const values = declarationOwners.get(this)._inline;
            return values ? Object.keys(values)[index >>> 0] || '' : '';
        }

        [Symbol.iterator]() {
            return Object.keys(declarationOwners.get(this)._inline ?? emptyAttributes)[
                Symbol.iterator
            ]();
        }

        setProperty(name, value, priority) {
            name = declarationName(name);
            const text = String(value ?? '');
            if (!text) {
                this.removeProperty(name);
                return;
            }
            const importance = String(priority ?? '').toLowerCase();
            if (importance && importance !== 'important') return;
            if (!/^[-a-z][-\w]*$/i.test(name) || propertyValue(text) !== text) return;
            const next = text + (importance ? ' !important' : '');
            const el = declarationOwners.get(this);
            const values = (el._inline ??= Object.create(null));
            if (values[name] === next) return;
            values[name] = next;
            styleChanged(el);
        }

        removeProperty(name) {
            const el = declarationOwners.get(this);
            name = declarationName(name);
            const values = el._inline;
            if (!values || !Object.hasOwn(values, name)) return '';
            const previous = propertyValue(values[name]);
            delete values[name];
            styleChanged(el);
            return previous;
        }

        getPropertyValue(name) {
            return propertyValue(declarationOwners.get(this)._inline?.[declarationName(name)] || '');
        }

        getPropertyPriority(name) {
            const value = declarationOwners.get(this)._inline?.[declarationName(name)] || '';
            return propertyValue(value) === value ? '' : 'important';
        }

        get cssText() {
            return serializeInline(declarationOwners.get(this)._inline);
        }

        set cssText(source) {
            const el = declarationOwners.get(this);
            el._inline = parseInline(source);
            styleChanged(el);
        }
    }

    const declarationHandler = {
        get(target, key, receiver) {
            if (typeof key !== 'string' || key in target) return Reflect.get(target, key, receiver);
            if (/^\d+$/.test(key)) return receiver.item(key) || undefined;
            return receiver.getPropertyValue(propertyName(key));
        },
        set(target, key, value, receiver) {
            if (typeof key !== 'string' || key in target)
                return Reflect.set(target, key, value, receiver);
            receiver.setProperty(propertyName(key), value);
            return true;
        },
    };

    function styleProxy(el) {
        const style = new Proxy(Object.create(CSSStyleDeclaration.prototype), declarationHandler);
        declarationOwners.set(style, el);
        return style;
    }

    define('CSSStyleDeclaration', CSSStyleDeclaration);
