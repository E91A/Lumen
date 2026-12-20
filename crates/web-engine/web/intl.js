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
