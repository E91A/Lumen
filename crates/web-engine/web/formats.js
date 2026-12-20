    const formats = lazyFeature('intl', () => ({ arrayFrom, clamp, language: page.language }));

    function installIntl() {
        Object.defineProperty(globalThis, 'Intl', {
            configurable: true,
            get() {
                const api = formats().api;
                Object.defineProperty(globalThis, 'Intl', {
                    value: api,
                    writable: true,
                    configurable: true,
                });
                return api;
            },
            set(value) {
                Object.defineProperty(globalThis, 'Intl', {
                    value,
                    writable: true,
                    configurable: true,
                });
            },
        });

        const method = (target, key, value) =>
            Object.defineProperty(target, key, { value, writable: true, configurable: true });
        method(Number.prototype, 'toLocaleString', function (locales, options) {
            return new (formats().NumberFormat)(locales, options).format(this.valueOf());
        });
        method(BigInt.prototype, 'toLocaleString', function (locales, options) {
            return new (formats().NumberFormat)(locales, options).format(this.valueOf());
        });
        for (const name of ['toLocaleString', 'toLocaleDateString', 'toLocaleTimeString']) {
            method(Date.prototype, name, function (locales, options = {}) {
                const time = this.getTime();
                if (!Number.isFinite(time)) return 'Invalid Date';
                const current = { ...options };
                const date = name !== 'toLocaleTimeString';
                const clock = name !== 'toLocaleDateString';
                if ((!date && current.dateStyle) || (!clock && current.timeStyle))
                    throw new TypeError('Unsupported date style');
                const fields = [
                    'year',
                    'month',
                    'day',
                    'weekday',
                    'hour',
                    'minute',
                    'second',
                    'dateStyle',
                    'timeStyle',
                ];
                if (fields.every(k => current[k] === undefined)) {
                    if (date) current.year = current.month = current.day = 'numeric';
                    if (clock) current.hour = current.minute = current.second = 'numeric';
                }
                return new (formats().DateTimeFormat)(locales, current).format(time);
            });
        }
    }
