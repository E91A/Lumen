    const headerLists = new WeakMap();

    function headerName(name) {
        const key = String(name);
        if (!/^[a-zA-Z0-9!#$%&'*+.^_\x60|~-]{1,256}$/.test(key))
            throw new TypeError('Invalid header name');
        return key.toLowerCase();
    }

    function changeHeader(list, name, value, append) {
        if (list.locked) throw new TypeError('Immutable headers');
        const key = headerName(name);
        const input = String(value);
        if (input.length > 8192) throw new RangeError('Header too large');
        const text = input.replace(/^[\t ]+|[\t ]+$/g, '');
        if (text.length > 8192 || /[^\t\x20-\x7e\x80-\xff]/.test(text))
            throw new TypeError('Invalid header value');
        const old = list.fields.get(key);
        const next = append && old !== undefined ? old + ', ' + text : text;
        const size = list.size - (old?.length ?? 0) + next.length;
        if (size > 8192 || (old === undefined && list.fields.size >= 64))
            throw new RangeError('Header limit reached');
        list.size = size;
        list.fields.set(key, next);
    }

    class Headers {
        constructor(init = undefined) {
            const list = { fields: new Map(), size: 0, locked: false };
            headerLists.set(this, list);
            if (init === undefined) return;
            if (!init || !['object', 'function'].includes(typeof init))
                throw new TypeError('Invalid headers');
            const fields = init[Symbol.iterator] ? init : Object.entries(init);
            let count = 0;
            for (const pair of fields) {
                if (++count > 128) throw new RangeError('Too many headers');
                if (!pair || typeof pair === 'string' || typeof pair[Symbol.iterator] !== 'function')
                    throw new TypeError('Expected a header pair');
                const parts = [];
                for (const part of pair) {
                    if (parts.length === 2) throw new TypeError('Expected a header pair');
                    parts.push(part);
                }
                if (parts.length !== 2) throw new TypeError('Expected a header pair');
                changeHeader(list, parts[0], parts[1], true);
            }
        }

        append(name, value) {
            changeHeader(headerLists.get(this), name, value, true);
        }

        set(name, value) {
            changeHeader(headerLists.get(this), name, value, false);
        }

        delete(name) {
            const list = headerLists.get(this);
            if (list.locked) throw new TypeError('Immutable headers');
            const key = headerName(name);
            list.size -= list.fields.get(key)?.length ?? 0;
            list.fields.delete(key);
        }

        has(name) {
            return headerLists.get(this).fields.has(headerName(name));
        }

        get(name) {
            return headerLists.get(this).fields.get(headerName(name)) ?? null;
        }

        *keys() {
            yield* [...headerLists.get(this).fields.keys()].sort();
        }

        *values() {
            for (const key of this.keys()) yield this.get(key);
        }

        *entries() {
            for (const key of this.keys()) yield [key, this.get(key)];
        }

        [Symbol.iterator]() {
            return this.entries();
        }

        forEach(fn, thisArg) {
            for (const [key, value] of this) fn.call(thisArg, value, key, this);
        }
    }

    define('Headers', Headers);
