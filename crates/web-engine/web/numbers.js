    function digitsOptions(options, defaults = 0, maximum = 3) {
        const minimumIntegerDigits = localeInteger(options, 'minimumIntegerDigits', 1, 21, 1);
        const minimumFractionDigits = localeInteger(
            options,
            'minimumFractionDigits',
            0,
            100,
            Math.min(defaults, localeInteger(options, 'maximumFractionDigits', 0, 100, maximum))
        );
        const maximumFractionDigits = localeInteger(
            options,
            'maximumFractionDigits',
            minimumFractionDigits,
            100,
            Math.max(minimumFractionDigits, maximum)
        );
        return { minimumIntegerDigits, minimumFractionDigits, maximumFractionDigits };
    }

    function decimalParts(value, shift, settings) {
        let text = typeof value === 'bigint' ? String(value) : String(Math.abs(value));
        if (text.length > 4096) throw new RangeError('Number too large to format');
        if (text[0] === '-') text = text.slice(1);
        const [digits, exp] = text.split('e');
        const parts = digits.split('.');
        const position = parts[0].length + Number(exp || 0) + shift;
        let raw = parts.join('');
        if (position <= 0) raw = '0'.repeat(1 - position) + raw;
        const i = Math.max(1, position);
        const end = i + settings.maximumFractionDigits;
        if (raw.length > end) {
            const round = raw[end] >= '5';
            raw = raw.slice(0, end);
            if (round) {
                let j = raw.length - 1;
                while (j >= 0 && raw[j] === '9') j--;
                raw =
                    j < 0
                        ? '1' + '0'.repeat(raw.length)
                        : raw.slice(0, j) + String(Number(raw[j]) + 1) + '0'.repeat(raw.length - j - 1);
            }
        }
        const full = raw.padEnd(end, '0');
        const split = full.length - settings.maximumFractionDigits;
        const integer = full
            .slice(0, split)
            .replace(/^0+(?=\d)/, '')
            .padStart(settings.minimumIntegerDigits, '0');
        const fraction = full
            .slice(split)
            .replace(/0+$/, '')
            .padEnd(settings.minimumFractionDigits, '0');
        return { integer, fraction };
    }

    function currencySymbol(code, display, french, british) {
        if (display === 'code') return code;
        switch (code) {
            case 'USD':
                return display === 'narrowSymbol' ? '$' : french ? '$US' : british ? 'US$' : '$';
            case 'EUR':
                return '€';
            case 'GBP':
                return french && display !== 'narrowSymbol' ? '£GB' : '£';
            case 'JPY':
                return french && display !== 'narrowSymbol' ? 'JPY' : '¥';
            case 'CAD':
                return display === 'narrowSymbol' ? '$' : french ? '$CA' : 'CA$';
            case 'AUD':
                return display === 'narrowSymbol' ? '$' : french ? '$AU' : 'A$';
            default:
                return code;
        }
    }

    class NumberFormat {
        constructor(locales, options = {}) {
            const { locale, french, british } = resolveLanguage(locales);
            const style = localeOption(
                options,
                'style',
                ['decimal', 'percent', 'currency', 'unit'],
                'decimal'
            );
            const notation = localeOption(options, 'notation', ['standard', 'compact'], 'standard');
            const signDisplay = localeOption(
                options,
                'signDisplay',
                ['auto', 'always', 'never', 'exceptZero', 'negative'],
                'auto'
            );
            const useGrouping =
                options.useGrouping === false
                    ? false
                    : options.useGrouping === 'min2'
                      ? 'min2'
                      : 'auto';
            let digits = 0;
            const settings = {
                locale,
                style,
                notation,
                signDisplay,
                useGrouping,
                numberingSystem: 'latn',
            };
            if (style === 'currency') {
                const currency = String(options.currency ?? '').toUpperCase();
                if (!currency) throw new TypeError('Expected currency');
                if (!/^[A-Z]{3}$/.test(currency)) throw new RangeError('Invalid currency');
                settings.currency = currency;
                settings.currencyDisplay = localeOption(
                    options,
                    'currencyDisplay',
                    ['code', 'symbol', 'narrowSymbol'],
                    'symbol'
                );
                digits = /^(?:JPY|KRW|CLP|VND|XAF|XOF|XPF)$/.test(currency)
                    ? 0
                    : /^(?:KWD|BHD|OMR|JOD|TND)$/.test(currency)
                      ? 3
                      : 2;
            }
            if (style === 'unit') {
                if (!options.unit) throw new TypeError('Expected unit');
                settings.unit = String(options.unit);
            }
            Object.assign(
                settings,
                digitsOptions(
                    options,
                    digits,
                    style === 'currency'
                        ? digits
                        : style === 'percent'
                          ? 0
                          : notation === 'compact'
                            ? 1
                            : 3
                )
            );
            this.settings = Object.freeze(settings);
            this.french = french;
            this.british = british;
            this.format = value => joinParts(this.formatToParts(value));
        }

        resolvedOptions() {
            return { ...this.settings };
        }

        formatToParts(input) {
            const s = this.settings;
            const value = typeof input === 'bigint' ? input : Number(input);
            const result = [];
            const part = (type, value) => result.push({ type, value });
            const negative = value < 0 || Object.is(value, -0);
            let shift = s.style === 'percent' ? 2 : 0;
            let unit = 0;
            if (s.notation === 'compact' && Number.isFinite(Number(value))) {
                unit = clamp(Math.floor((Math.log10(Math.abs(Number(value))) + shift) / 3), 0, 4);
                shift -= 3 * unit;
            }
            const number =
                typeof value === 'bigint' || Number.isFinite(value)
                    ? decimalParts(value, shift, s)
                    : null;
            const zero = number ? !/[1-9]/.test(number.integer + number.fraction) : Number.isNaN(value);
            if (
                negative &&
                s.signDisplay !== 'never' &&
                (!zero || !['negative', 'exceptZero'].includes(s.signDisplay))
            )
                part('minusSign', '-');
            else if (
                !negative &&
                (s.signDisplay === 'always' || (!zero && s.signDisplay === 'exceptZero'))
            )
                part('plusSign', '+');
            const currency =
                s.currency && currencySymbol(s.currency, s.currencyDisplay, this.french, this.british);
            if (currency && !this.french) {
                part('currency', currency);
                if (/[A-Z]$/.test(currency)) result.push(textPart('\u00a0'));
            }
            if (number) {
                const { integer, fraction } = number;
                if (s.useGrouping && integer.length >= (s.useGrouping === 'min2' ? 5 : 4)) {
                    let i = integer.length % 3 || 3;
                    part('integer', integer.slice(0, i));
                    for (; i < integer.length; i += 3) {
                        part('group', this.french ? '\u202f' : ',');
                        part('integer', integer.slice(i, i + 3));
                    }
                } else part('integer', integer);
                if (fraction) {
                    part('decimal', this.french ? ',' : '.');
                    part('fraction', fraction);
                }
            } else if (Number.isNaN(value)) part('nan', 'NaN');
            else part('infinity', '∞');
            if (unit) {
                if (this.french) result.push(textPart('\u00a0'));
                part(
                    'compact',
                    (this.french ? ['', 'k', 'M', 'Md', 'Bn'] : ['', 'K', 'M', 'B', 'T'])[unit]
                );
            }
            if (this.french && (currency || s.style === 'percent')) result.push(textPart('\u00a0'));
            if (currency && this.french) part('currency', currency);
            if (s.style === 'percent') part('percentSign', '%');
            if (s.unit) {
                const short = {
                    meter: 'm',
                    kilometer: 'km',
                    hour: 'hr',
                    second: 'sec',
                    byte: 'byte',
                    gram: 'g',
                    kilogram: 'kg',
                    liter: 'L',
                };
                result.push(textPart(' '));
                part('unit', Object.hasOwn(short, s.unit) ? short[s.unit] : s.unit);
            }
            return result;
        }
    }

    class PluralRules {
        constructor(locales, options = {}) {
            const { locale, french } = resolveLanguage(locales);
            const type = localeOption(options, 'type', ['cardinal', 'ordinal'], 'cardinal');
            this.settings = Object.freeze({ locale, type, ...digitsOptions(options) });
            this.french = french;
        }

        resolvedOptions() {
            const ordinal = this.settings.type === 'ordinal';
            const pluralCategories = this.french
                ? ordinal
                    ? ['one', 'other']
                    : ['many', 'one', 'other']
                : ordinal
                  ? ['few', 'one', 'two', 'other']
                  : ['one', 'other'];
            return { ...this.settings, pluralCategories };
        }

        select(input) {
            const n = Math.abs(Number(input));
            if (!Number.isFinite(n)) return 'other';
            const { integer, fraction } = decimalParts(n, 0, this.settings);
            const i = Number(integer);
            if (this.settings.type === 'ordinal') {
                if (Number(fraction)) return 'other';
                if (this.french) return i === 1 ? 'one' : 'other';
                if (i % 100 >= 11 && i % 100 <= 13) return 'other';
                return ['other', 'one', 'two', 'few'][i % 10] ?? 'other';
            }
            if (this.french)
                return i === 0 || i === 1 ? 'one' : !fraction && i % 1000000 === 0 ? 'many' : 'other';
            return i === 1 && !fraction ? 'one' : 'other';
        }
    }
