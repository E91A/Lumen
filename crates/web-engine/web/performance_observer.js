    function performanceObservers(entries) {
        const types = Object.freeze(['mark', 'measure', 'navigation']);
        const active = new Set();
        const observers = new WeakMap();
        const lists = new WeakMap();
        let scheduled = 0;

        class PerformanceObserverEntryList {
            constructor(token, records) {
                if (token !== timelineToken) throw new TypeError('Illegal constructor');
                lists.set(this, records);
            }

            getEntries() {
                return timingEntries(lists.get(this));
            }

            getEntriesByType(type) {
                return timingEntries(lists.get(this), undefined, String(type));
            }

            getEntriesByName(name, type) {
                return timingEntries(lists.get(this), String(name), type);
            }
        }

        function deliver() {
            scheduled = 0;
            for (const observer of [...active]) {
                const state = observers.get(observer);
                if (!state.pending.length) continue;
                const records = new PerformanceObserverEntryList(timelineToken, state.pending);
                const droppedEntriesCount = state.dropped;
                state.pending = [];
                state.dropped = 0;
                attempt(() =>
                    state.callback.call(observer, records, observer, { droppedEntriesCount })
                );
            }
        }

        function enqueue(state, entry) {
            if (state.pending.length < 64) state.pending.push(entry);
            else state.dropped++;
            if (!scheduled) scheduled = later(deliver, 1, false, []);
        }

        class PerformanceObserver {
            constructor(callback) {
                if (typeof callback !== 'function') throw new TypeError('Expected observer callback');
                observers.set(this, { callback, types: new Set(), pending: [], dropped: 0 });
            }

            static get supportedEntryTypes() {
                return types;
            }

            observe(options = {}) {
                const { entryTypes, type, buffered } = options;
                const multiple = entryTypes !== undefined;
                if (multiple === (type !== undefined) || (multiple && buffered !== undefined))
                    throw new TypeError('Specify either type or entryTypes');
                const state = observers.get(this);
                if (state.multiple !== undefined && state.multiple !== multiple)
                    throw new DOMException('Observer mode cannot change', 'InvalidModificationError');
                state.multiple = multiple;
                const requested = new Set();
                if (multiple) {
                    if (typeof entryTypes !== 'object') throw new TypeError('Expected entry types');
                    let count = 0;
                    for (const name of entryTypes) {
                        if (++count > 64) throw new TypeError('Too many entry types');
                        const value = String(name);
                        if (types.includes(value)) requested.add(value);
                    }
                } else {
                    const value = String(type);
                    if (types.includes(value)) requested.add(value);
                }
                if (!requested.size) return;
                if (!active.has(this) && active.size >= 8)
                    throw new DOMException('Too many timing observers', 'QuotaExceededError');
                if (multiple) state.types = requested;
                else for (const kind of requested) state.types.add(kind);
                active.add(this);
                if (buffered)
                    for (const entry of entries)
                        if (
                            requested.has(entry.entryType) &&
                            (entry.entryType !== 'navigation' || 'loadEventEnd' in navigationTimes)
                        )
                            enqueue(state, entry);
            }

            takeRecords() {
                const state = observers.get(this);
                const result = state.pending;
                state.pending = [];
                return result;
            }

            disconnect() {
                const state = observers.get(this);
                state.types.clear();
                state.pending = [];
                state.dropped = 0;
                active.delete(this);
            }
        }

        define('PerformanceObserver', PerformanceObserver);
        define('PerformanceObserverEntryList', PerformanceObserverEntryList);
        return entry => {
            for (const observer of active) {
                const state = observers.get(observer);
                if (state.types.has(entry.entryType)) enqueue(state, entry);
            }
        };
    }
