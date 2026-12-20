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
                    InvalidStateError: 11,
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

    let inActivation = false;
    let reloadRequested = false;

    function withActivation(callback) {
        reloadRequested = false;
        inActivation = true;
        try {
            callback();
        } finally {
            inActivation = false;
        }
    }

    function pageLocation(url) {
        Object.defineProperty(url, 'reload', {
            enumerable: true,
            value() {
                if (reloadRequested) return;
                if (
                    !inActivation ||
                    page.local ||
                    !page.scripts ||
                    url !== page.location ||
                    !port.request('RELOAD', 0)
                )
                    throw new DOMException('A user action is required to reload', 'SecurityError');
                reloadRequested = true;
                inActivation = false;
            },
        });
        return Object.freeze(url);
    }

    const histories = new WeakMap();

    function moveHistory(record, next) {
        record.index = next;
        const entry = record.entries[next];
        if (page.location.href !== entry.location.href) dirty();
        record.state = cloneData(entry.state);
        page.location = entry.location;
        page.baseURL = page.location.href.split('#')[0];
    }

    function saveHistory(history, replace, state, url) {
        const record = histories.get(history);
        const snapshot = cloneData(state);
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
            location = pageLocation(next);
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
