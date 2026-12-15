    const storageAreas = new WeakMap();

    class Storage {
        constructor() {
            throw new TypeError('Illegal constructor');
        }

        get length() {
            return storageAreas.get(this).items.size;
        }

        key(index) {
            const items = storageAreas.get(this).items;
            if (!arguments.length) throw new TypeError('Expected index');
            let position = Number(index) >>> 0;
            if (position >= items.size) return null;
            for (const name of items.keys()) if (!position--) return name;
            return null;
        }

        getItem(name) {
            if (!arguments.length) throw new TypeError('Expected key');
            return storageAreas.get(this).items.get(String(name)) ?? null;
        }

        setItem(name, value) {
            if (arguments.length < 2) throw new TypeError('Expected key and value');
            const area = storageAreas.get(this);
            name = String(name);
            value = String(value);
            const previous = area.items.get(name);
            const next =
                area.size + value.length + (previous === undefined ? name.length : -previous.length);
            if (next > 8192 || (previous === undefined && area.items.size >= 128))
                throw new DOMException('Storage quota reached', 'QuotaExceededError');
            area.items.set(name, value);
            area.size = next;
        }

        removeItem(name) {
            if (!arguments.length) throw new TypeError('Expected key');
            const area = storageAreas.get(this);
            name = String(name);
            const previous = area.items.get(name);
            if (area.items.delete(name)) area.size -= name.length + previous.length;
        }

        clear() {
            const area = storageAreas.get(this);
            area.items.clear();
            area.size = 0;
        }

        get [Symbol.toStringTag]() {
            return 'Storage';
        }
    }

    function documentStorage() {
        const area = { items: new Map(), size: 0 };
        const target = Object.create(Storage.prototype);
        storageAreas.set(target, area);
        const visible = k => typeof k === 'string' && !(k in target) && area.items.has(k);
        const storage = new Proxy(target, {
            get(t, k, receiver) {
                return visible(k) ? area.items.get(k) : Reflect.get(t, k, receiver);
            },
            has(t, k) {
                return k in t || visible(k);
            },
            set(t, k, v) {
                if (typeof k !== 'string') return false;
                t.setItem(k, v);
                return true;
            },
            deleteProperty(t, k) {
                if (typeof k === 'string') t.removeItem(k);
                return true;
            },
            ownKeys() {
                return [...area.items.keys()].filter(visible);
            },
            getOwnPropertyDescriptor(t, k) {
                return visible(k)
                    ? { value: area.items.get(k), configurable: true, enumerable: true, writable: true }
                    : undefined;
            },
            defineProperty(t, k, descriptor) {
                if (
                    typeof k !== 'string' ||
                    !('value' in descriptor) ||
                    descriptor.configurable === false
                )
                    return false;
                t.setItem(k, descriptor.value);
                return true;
            },
            preventExtensions() {
                return false;
            },
            setPrototypeOf() {
                return false;
            },
        });
        storageAreas.set(storage, area);
        return storage;
    }

    function installStorage() {
        define('Storage', Storage);
        for (const name of ['sessionStorage', 'localStorage']) {
            let storage;
            Object.defineProperty(globalThis, name, {
                get: () => (storage ??= documentStorage()),
                configurable: true,
                enumerable: true,
            });
        }
    }
