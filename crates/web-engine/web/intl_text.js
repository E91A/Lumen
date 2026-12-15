    class ListFormat {
        constructor(locales, options = {}) {
            const { locale, french, british } = resolveLanguage(locales);
            const type = localeOption(
                options,
                'type',
                ['conjunction', 'disjunction', 'unit'],
                'conjunction'
            );
            const style = localeOption(options, 'style', ['long', 'short', 'narrow'], 'long');
            this.settings = { locale, type, style };
            this.french = french;
            this.american = !french && !british;
        }

        resolvedOptions() {
            return { ...this.settings };
        }

        format(items) {
            return joinParts(this.formatToParts(items));
        }

        formatToParts(items = []) {
            const list = [];
            for (const item of items) {
                if (typeof item !== 'string') throw new TypeError('Expected list of strings');
                if (list.length === 2048) throw new RangeError('List is too long');
                list.push(item);
            }
            const result = [];
            const { type, style } = this.settings;
            const join =
                type === 'unit' || (style === 'narrow' && type === 'conjunction')
                    ? ''
                    : type === 'disjunction'
                      ? this.french
                          ? 'ou'
                          : 'or'
                      : this.french
                        ? 'et'
                        : style === 'short'
                          ? '&'
                          : 'and';
            for (const [index, value] of list.entries()) {
                if (index) {
                    const last = index === list.length - 1;
                    const comma = this.american && list.length > 2 ? ', ' : ' ';
                    result.push(
                        textPart(
                            last && join
                                ? comma + join + ' '
                                : type === 'unit' && style === 'narrow'
                                  ? ' '
                                  : ', '
                        )
                    );
                }
                result.push({ type: 'element', value });
            }
            return result;
        }
    }

    class RelativeTimeFormat {
        constructor(locales, options = {}) {
            const { locale, french } = resolveLanguage(locales);
            const style = localeOption(options, 'style', ['long', 'short', 'narrow'], 'long');
            const numeric = localeOption(options, 'numeric', ['auto', 'always'], 'always');
            this.settings = { locale, style, numeric, numberingSystem: 'latn' };
            this.french = french;
            this.numbers = new NumberFormat(locale);
        }

        resolvedOptions() {
            return { ...this.settings };
        }

        format(value, unit) {
            return joinParts(this.formatToParts(value, unit));
        }

        formatToParts(value, unit) {
            const n = Number(value);
            const key = String(unit).replace(/s$/, '');
            const index = [
                'second',
                'minute',
                'hour',
                'day',
                'week',
                'month',
                'quarter',
                'year',
            ].indexOf(key);
            if (!Number.isFinite(n) || index === -1) throw new RangeError('Invalid relative time');
            const fr = this.french;
            if (this.settings.numeric === 'auto' && Number.isInteger(n) && n >= -1 && n <= 1) {
                if (index === 3)
                    return [
                        textPart(
                            (fr
                                ? ['hier', 'aujourd’hui', 'demain']
                                : ['yesterday', 'today', 'tomorrow'])[n + 1]
                        ),
                    ];
                if (index === 0 && !n) return [textPart(fr ? 'maintenant' : 'now')];
                if (index > 3 && !fr) return [textPart(['last', 'this', 'next'][n + 1] + ' ' + key)];
            }
            const past = n < 0 || Object.is(n, -0);
            const result = [];
            const prefix = fr ? (past ? 'il y a ' : 'dans ') : past ? '' : 'in ';
            if (prefix) result.push(textPart(prefix));
            for (const item of this.numbers.formatToParts(Math.abs(n)))
                result.push({ ...item, unit: key });
            let noun = fr
                ? ['seconde', 'minute', 'heure', 'jour', 'semaine', 'mois', 'trimestre', 'an'][index]
                : key;
            if (this.settings.style === 'long') {
                if ((fr ? Math.abs(n) >= 2 : Math.abs(n) !== 1) && noun !== 'mois') noun += 's';
            } else
                noun = (
                    fr
                        ? ['s', 'min', 'h', 'j', 'sem.', 'mois', 'trim.', 'an']
                        : ['sec.', 'min.', 'hr.', 'day', 'wk.', 'mo.', 'qtr.', 'yr.']
                )[index];
            result.push(textPart(' ' + noun + (past && !fr ? ' ago' : '')));
            return result;
        }
    }

    class DisplayNames {
        constructor(locales, options = {}) {
            const { locale, french } = resolveLanguage(locales);
            if (!options.type) throw new TypeError('Expected display name type');
            const type = localeOption(options, 'type', [
                'language',
                'region',
                'currency',
                'script',
                'calendar',
                'dateTimeField',
            ]);
            const style = localeOption(options, 'style', ['long', 'short', 'narrow'], 'long');
            const fallback = localeOption(options, 'fallback', ['code', 'none'], 'code');
            this.settings = { locale, style, type, fallback };
            this.french = french;
        }

        resolvedOptions() {
            return { ...this.settings };
        }

        of(input) {
            const { type, fallback } = this.settings;
            const code = String(input);
            const names = {
                language: {
                    en: ['English', 'anglais'],
                    fr: ['French', 'français'],
                    de: ['German', 'allemand'],
                    es: ['Spanish', 'espagnol'],
                    it: ['Italian', 'italien'],
                    pt: ['Portuguese', 'portugais'],
                    nl: ['Dutch', 'néerlandais'],
                    ja: ['Japanese', 'japonais'],
                },
                region: {
                    US: ['United States', 'États-Unis'],
                    GB: ['United Kingdom', 'Royaume-Uni'],
                    CA: ['Canada', 'Canada'],
                    DE: ['Germany', 'Allemagne'],
                    FR: ['France', 'France'],
                    ES: ['Spain', 'Espagne'],
                    IT: ['Italy', 'Italie'],
                    BE: ['Belgium', 'Belgique'],
                    JP: ['Japan', 'Japon'],
                },
                currency: {
                    EUR: ['Euro', 'euro'],
                    USD: ['US Dollar', 'dollar des États-Unis'],
                    GBP: ['British Pound', 'livre sterling'],
                },
                script: { Latn: ['Latin', 'latin'] },
                calendar: { gregory: ['Gregorian Calendar', 'calendrier grégorien'] },
                dateTimeField: {
                    year: ['year', 'année'],
                    month: ['month', 'mois'],
                    day: ['day', 'jour'],
                },
            };
            const list = names[type];
            if (Object.hasOwn(list, code)) return list[code][Number(this.french)];
            return fallback === 'code' ? code : undefined;
        }
    }
