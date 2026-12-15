    class DOMException extends Error {
        constructor(message = '', name = 'Error') {
            super(String(message));
            this.name = String(name);
            this.code =
                {
                    __proto__: null,
                    IndexSizeError: 1,
                    NotSupportedError: 9,
                    SyntaxError: 12,
                    DataCloneError: 25,
                    SecurityError: 18,
                    QuotaExceededError: 22,
                }[this.name] || 0;
        }
    }

    class PopStateEvent extends Event {
        constructor(type, options = {}) {
            super(type, options);
            this.state = options.state ?? null;
        }
    }

    class HashChangeEvent extends Event {
        constructor(type, options = {}) {
            super(type, options);
            this.oldURL = String(options.oldURL ?? '');
            this.newURL = String(options.newURL ?? '');
        }
    }

    function snapshotHistory(input) {
        const seen = new Map();
        let budget = 32768;

        function charge(bytes) {
            budget -= bytes;
            if (budget < 0) throw new DOMException('History state is too large', 'QuotaExceededError');
        }

        function clone(value, depth) {
            charge(16);
            if (typeof value === 'string') charge(2 * value.length);
            if (typeof value === 'bigint') charge(value.toString(16).length);
            if (
                value == null ||
                ['boolean', 'string', 'number', 'bigint', 'undefined'].includes(typeof value)
            )
                return value;
            if (seen.has(value)) return seen.get(value);
            if (depth > 32 || seen.size >= 256)
                throw new DOMException('History state is too complex', 'QuotaExceededError');
            if (
                typeof value !== 'object' ||
                value instanceof Node ||
                value instanceof Promise ||
                value instanceof WeakMap ||
                value instanceof WeakSet
            )
                throw new DOMException('Invalid history state', 'DataCloneError');
            let out;
            if (blobData.has(value)) {
                const data = blobData.get(value);
                charge(data.bytes.length + 2 * data.type.length + 2 * (data.name?.length ?? 0));
                out = copyBlob(data);
            } else if (value instanceof Date) out = new Date(value.getTime());
            else if (value instanceof RegExp) {
                charge(2 * value.source.length);
                out = new RegExp(value.source, value.flags);
            } else if (value instanceof ArrayBuffer) {
                charge(value.byteLength);
                out = value.slice(0);
            } else if (ArrayBuffer.isView(value)) {
                const bytes = clone(value.buffer, depth + 1);
                out = new value.constructor(
                    bytes,
                    value.byteOffset,
                    value instanceof DataView ? value.byteLength : value.length
                );
            } else if (value instanceof Map) {
                out = new Map();
                seen.set(value, out);
                for (const [k, v] of value) out.set(clone(k, depth + 1), clone(v, depth + 1));
            } else if (value instanceof Set) {
                out = new Set();
                seen.set(value, out);
                for (const v of value) out.add(clone(v, depth + 1));
            } else {
                if (Array.isArray(value)) {
                    charge(4 * value.length);
                    out = new Array(value.length);
                } else out = {};
                seen.set(value, out);
                for (const key of Object.keys(value)) {
                    charge(24 + 2 * key.length);
                    Object.defineProperty(out, key, {
                        enumerable: true,
                        configurable: true,
                        writable: true,
                        value: clone(value[key], depth + 1),
                    });
                }
            }
            seen.set(value, out);
            return out;
        }

        return clone(input, 0);
    }

    const histories = new WeakMap();

    function moveHistory(record, next) {
        record.index = next;
        const entry = record.entries[next];
        if (page.location.href !== entry.location.href) dirty();
        record.state = snapshotHistory(entry.state);
        page.location = entry.location;
        page.baseURL = page.location.href.split('#')[0];
    }

    function saveHistory(history, replace, state, url) {
        const record = histories.get(history);
        const snapshot = snapshotHistory(state);
        let location = page.location;
        if (url != null && url !== '') {
            const next = attempt(() => new URL(url, location.href));
            if (
                !next ||
                next.protocol !== location.protocol ||
                next.origin !== record.origin ||
                next.href.length > 480 ||
                (page.local && next.href !== location.href)
            )
                throw new DOMException('History cannot change the site', 'SecurityError');
            location = Object.freeze(next);
        }
        const index = record.index + (replace ? 0 : 1);
        const entry = { state: snapshot, location, scroll: record.entries[record.index].scroll };
        if (replace) record.entries[index] = entry;
        else record.entries.splice(index, Infinity, entry);
        if (record.entries.length > 16) record.entries.shift();
        moveHistory(record, Math.min(index, record.entries.length - 1));
    }

    class History {
        constructor() {
            throw new TypeError('Illegal constructor');
        }

        get length() {
            return histories.get(this).entries.length;
        }

        get state() {
            return histories.get(this).state;
        }

        get scrollRestoration() {
            const record = histories.get(this);
            return record.entries[record.index].scroll;
        }

        set scrollRestoration(value) {
            const record = histories.get(this);
            if (value === 'auto' || value === 'manual') record.entries[record.index].scroll = value;
        }

        replaceState(state, unused, url = null) {
            if (arguments.length < 2) throw new TypeError('History requires two arguments');
            saveHistory(this, true, state, url);
        }

        pushState(state, unused, url = null) {
            if (arguments.length < 2) throw new TypeError('History requires two arguments');
            saveHistory(this, false, state, url);
        }

        back() {
            this.go(-1);
        }

        forward() {
            this.go(1);
        }

        go(delta = 0) {
            const offset = Number(delta) | 0;
            if (!offset) return;
            const record = histories.get(this);
            later(
                () => {
                    const next = record.index + offset;
                    if (next < 0 || next >= record.entries.length) return;
                    const prev = page.location;
                    moveHistory(record, next);
                    const now = page.location;
                    globalThis.dispatchEvent(new PopStateEvent('popstate', { state: record.state }));
                    if (prev.hash !== now.hash)
                        globalThis.dispatchEvent(
                            new HashChangeEvent('hashchange', { oldURL: prev.href, newURL: now.href })
                        );
                },
                0,
                false,
                []
            );
        }
    }

    function installHistory() {
        const history = Object.create(History.prototype);
        histories.set(history, {
            origin: page.location.origin,
            index: 0,
            state: null,
            entries: [{ location: page.location, state: null, scroll: 'auto' }],
        });
        Object.defineProperty(globalThis, 'location', {
            get: () => page.location,
            enumerable: true,
            configurable: true,
        });
        define('history', history);
    }

    for (const cls of [History, PopStateEvent, HashChangeEvent, DOMException]) define(cls.name, cls);
