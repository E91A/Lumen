    function intlNamespace() {
        const api = { getCanonicalLocales, Locale };
        for (const format of [
            NumberFormat,
            DateTimeFormat,
            PluralRules,
            RelativeTimeFormat,
            ListFormat,
            DisplayNames,
        ]) {
            Object.defineProperty(format, 'supportedLocalesOf', {
                value: supportedLocalesOf,
                configurable: true,
                writable: true,
            });
            const legacy = format === NumberFormat || format === DateTimeFormat;
            api[format.name] = legacy
                ? new Proxy(format, { apply: (target, self, args) => new target(...args) })
                : format;
        }
        Object.defineProperty(api, Symbol.toStringTag, { value: 'Intl' });
        return api;
    }

    function installIntl() {
        Object.defineProperty(globalThis, 'Intl', {
            configurable: true,
            get() {
                const api = intlNamespace();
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
            return new NumberFormat(locales, options).format(this.valueOf());
        });
        method(BigInt.prototype, 'toLocaleString', function (locales, options) {
            return new NumberFormat(locales, options).format(this.valueOf());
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
                return new DateTimeFormat(locales, current).format(time);
            });
        }
    }
