    class NodeList extends Array {
        item(index) {
            return this[index >>> 0] ?? null;
        }
    }

    const collectionViews = new WeakMap();
    const childCollections = new WeakMap();
    let collectionVersion = 0;

    function collectionItems(collection) {
        return collectionViews.get(collection).items();
    }

    class HTMLCollection {
        get length() {
            return collectionItems(this).length;
        }

        item(index) {
            return collectionItems(this)[index >>> 0] ?? null;
        }

        namedItem(key) {
            const name = String(key);
            return name ? (collectionViews.get(this).names().get(name) ?? null) : null;
        }

        [Symbol.iterator]() {
            return Array.prototype.values.call(this);
        }
    }

    function collectionIndex(key) {
        return (
            typeof key === 'string' &&
            key.length <= 10 &&
            key !== '4294967295' &&
            String(key >>> 0) === key
        );
    }

    class CollectionView {
        constructor(read, named) {
            this.read = read;
            this.named = named;
            this.version = -1;
        }

        items() {
            if (this.version !== collectionVersion) {
                this.list = this.read();
                this.lookup = null;
                this.version = collectionVersion;
            }
            return this.list;
        }

        names() {
            const list = this.items();
            if (this.lookup) return this.lookup;
            const result = new Map();
            for (const element of list) {
                const id = element.id;
                if (id && !result.has(id)) result.set(id, element);
                if (element.namespaceURI !== htmlNamespace) continue;
                const name = element.getAttribute('name');
                if (name && !result.has(name)) result.set(name, element);
            }
            return (this.lookup = result);
        }

        namedKey(target, key) {
            return this.named && typeof key === 'string' && !(key in target) && this.names().has(key);
        }

        get(target, key, receiver) {
            if (key === 'length') return this.items().length;
            if (collectionIndex(key)) return this.items()[key];
            if (this.namedKey(target, key)) return this.lookup.get(key);
            return Reflect.get(target, key, receiver);
        }

        has(target, key) {
            if (collectionIndex(key)) return Number(key) < this.items().length;
            return key in target || this.namedKey(target, key);
        }

        ownKeys(target) {
            const keys = [];
            const length = this.items().length;
            for (let i = 0; i < length; ++i) keys.push(String(i));
            if (this.named)
                for (const name of this.names().keys())
                    if (!collectionIndex(name) && !(name in target)) keys.push(name);
            return keys.concat(Reflect.ownKeys(target));
        }

        getOwnPropertyDescriptor(target, key) {
            if (collectionIndex(key)) {
                const list = this.items();
                if (Number(key) >= list.length) return undefined;
                return { value: list[key], configurable: true, enumerable: true, writable: false };
            }
            if (this.namedKey(target, key))
                return {
                    value: this.lookup.get(key),
                    configurable: true,
                    enumerable: false,
                    writable: false,
                };
            const descriptor = Reflect.getOwnPropertyDescriptor(target, key);
            if (key === 'length' && descriptor) descriptor.value = this.items().length;
            return descriptor;
        }

        set(target, key, value, receiver) {
            if (key === 'length' || collectionIndex(key) || this.namedKey(target, key)) return false;
            return Reflect.set(target, key, value, receiver);
        }

        defineProperty(target, key, descriptor) {
            if (key === 'length' || collectionIndex(key) || this.namedKey(target, key)) return false;
            return Reflect.defineProperty(target, key, descriptor);
        }

        deleteProperty(target, key) {
            if (collectionIndex(key)) return Number(key) >= this.items().length;
            if (this.namedKey(target, key)) return false;
            return Reflect.deleteProperty(target, key);
        }

        preventExtensions() {
            return false;
        }
    }

    function liveCollection(read, target = new HTMLCollection()) {
        const view = new CollectionView(read, target instanceof HTMLCollection);
        const collection = new Proxy(target, view);
        collectionViews.set(collection, view);
        return collection;
    }

    function elementChildren(parent) {
        let collection = childCollections.get(parent);
        if (!collection) {
            collection = liveCollection(() => parent.childNodes.filter(node => node.nodeType === 1));
            childCollections.set(parent, collection);
        }
        return collection;
    }
