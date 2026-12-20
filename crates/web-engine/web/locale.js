    function localeParts(value) {
        const source = String(value);
        if (source.length > 128 || !/^[a-z]{2,3}(?:-[a-z0-9]{1,8})*$/i.test(source))
            throw new RangeError('Invalid language tag');
        const parts = source.toLowerCase().split('-');
        const language = parts.shift();
        let script, region;
        if (/^[a-z]{4}$/.test(parts[0] || '')) {
            const token = parts.shift();
            script = token[0].toUpperCase() + token.slice(1);
        }
        if (/^([a-z]{2}|\d{3})$/.test(parts[0] || '')) region = parts.shift().toUpperCase();
        if (parts.length && parts[0].length !== 1 && !/^(?:\d\w{3}|\w{5,8})$/.test(parts[0]))
            throw new RangeError('Invalid language tag');
        if (parts.at(-1)?.length === 1) throw new RangeError('Invalid language extension');
        return { language, script, region, parts };
    }

    class Locale {
        constructor(tag, options = {}) {
            const parts = localeParts(tag);
            this.language = String(options.language ?? parts.language).toLowerCase();
            this.script = options.script ? localeParts('en-' + options.script).script : parts.script;
            this.region = options.region ? String(options.region).toUpperCase() : parts.region;
            this.baseName = [this.language, this.script, this.region].filter(Boolean).join('-');
            this.tag = [this.baseName, ...parts.parts].join('-');
            localeParts(this.tag);
        }

        toString() {
            return this.tag;
        }

        maximize() {
            const language = this.language;
            const region =
                this.region ?? (language === 'fr' ? 'FR' : language === 'en' ? 'US' : undefined);
            return region
                ? new Locale(this.tag, { script: this.script || 'Latn', region })
                : new Locale(this.tag);
        }

        minimize() {
            const short = new Locale(this.language);
            if (short.maximize().baseName === this.maximize().baseName) return short;
            return new Locale(this.baseName);
        }
    }

    function getCanonicalLocales(locales) {
        if (locales === undefined) return [];
        const list =
            typeof locales === 'string' || locales instanceof Locale ? [locales] : arrayFrom(locales);
        const result = new Set();
        for (const tag of list) {
            if (typeof tag !== 'string' && (typeof tag !== 'object' || tag === null))
                throw new TypeError('Expected language tag');
            result.add(String(new Locale(tag)));
        }
        return arrayFrom(result);
    }

    function supportedLocalesOf(locales) {
        return getCanonicalLocales(locales).filter(tag => /^(?:en|fr)(?:-|$)/.test(tag));
    }

    function resolveLanguage(locales) {
        const tag = supportedLocalesOf(locales)[0] ?? language ?? 'en-US';
        const locale = new Locale(tag);
        const french = locale.language === 'fr';
        const british = locale.region === 'GB' && !french;
        return {
            french,
            british,
            locale: french
                ? tag === 'fr'
                    ? 'fr'
                    : 'fr-FR'
                : british
                  ? 'en-GB'
                  : tag === 'en'
                    ? 'en'
                    : 'en-US',
        };
    }

    function localeOption(options, key, allowed, defaultValue) {
        if (options[key] === undefined) return defaultValue;
        const value = String(options[key]);
        if (!allowed.includes(value)) throw new RangeError('Invalid ' + key);
        return value;
    }

    function localeInteger(options, key, min, max, fallback) {
        if (options[key] === undefined) return fallback;
        const value = Math.floor(Number(options[key]));
        if (!Number.isFinite(value) || value < min || value > max)
            throw new RangeError('Invalid ' + key);
        return value;
    }

    function joinParts(parts) {
        return parts.map(part => part.value).join('');
    }

    function textPart(value) {
        return { type: 'literal', value };
    }
