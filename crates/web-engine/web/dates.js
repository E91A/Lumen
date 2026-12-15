    const calendarNames = [
        {
            months: 'January February March April May June July August September October November December'.split(
                ' '
            ),
            short: 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' '),
            days: 'Sunday Monday Tuesday Wednesday Thursday Friday Saturday'.split(' '),
            brief: 'Sun Mon Tue Wed Thu Fri Sat'.split(' '),
        },
        {
            months: 'janvier février mars avril mai juin juillet août septembre octobre novembre décembre'.split(
                ' '
            ),
            short: 'janv. févr. mars avr. mai juin juil. août sept. oct. nov. déc.'.split(' '),
            days: 'dimanche lundi mardi mercredi jeudi vendredi samedi'.split(' '),
            brief: 'dim. lun. mar. mer. jeu. ven. sam.'.split(' '),
        },
    ];

    function dateComponents(options, american) {
        const result = {};
        const numeric = ['numeric', '2-digit'];
        const names = ['short', 'long', 'narrow'];
        const styles = ['full', 'long', 'medium', 'short'];
        for (const key of [
            'year',
            'month',
            'day',
            'weekday',
            'hour',
            'minute',
            'second',
            'timeZoneName',
        ]) {
            const allowed =
                key === 'month'
                    ? [...numeric, ...names]
                    : key === 'weekday'
                      ? names
                      : key === 'timeZoneName'
                        ? ['short', 'long']
                        : numeric;
            const value = localeOption(options, key, allowed, undefined);
            if (value !== undefined) result[key] = value;
        }
        const date = localeOption(options, 'dateStyle', styles, undefined);
        const time = localeOption(options, 'timeStyle', styles, undefined);
        if ((date || time) && Object.keys(result).length)
            throw new TypeError('Styles cannot be mixed with individual date fields');
        if (date) {
            result.year = date === 'short' && american ? '2-digit' : 'numeric';
            result.month =
                date === 'short'
                    ? american
                        ? 'numeric'
                        : '2-digit'
                    : date === 'medium'
                      ? 'short'
                      : 'long';
            result.day = date === 'short' && !american ? '2-digit' : 'numeric';
            if (date === 'full') result.weekday = 'long';
        }
        if (time) {
            result.hour = american ? 'numeric' : '2-digit';
            result.minute = '2-digit';
            if (time !== 'short') result.second = '2-digit';
            if (time === 'long' || time === 'full')
                result.timeZoneName = time === 'full' ? 'long' : 'short';
        }
        if (!Object.keys(result).length || Object.keys(result).every(k => k === 'timeZoneName')) {
            result.year = 'numeric';
            result.month = result.day = american ? 'numeric' : '2-digit';
        }
        if (result.hour) {
            result.hour12 =
                options.hour12 === undefined
                    ? options.hourCycle
                        ? ['h11', 'h12'].includes(options.hourCycle)
                        : american
                    : !!options.hour12;
            result.hourCycle = result.hour12 ? 'h12' : 'h23';
            if (!result.hour12) result.hour = '2-digit';
            if (result.minute) result.minute = '2-digit';
        }
        if (result.minute && result.second) result.second = '2-digit';
        return result;
    }

    class DateTimeFormat {
        constructor(locales, options = {}) {
            const { locale, french, british } = resolveLanguage(locales);
            const zone = String(options.timeZone ?? 'UTC');
            if (!/^(?:Etc\/)?(?:UTC|GMT)$/i.test(zone)) throw new RangeError('Unsupported time zone');
            this.locale = locale;
            this.french = french;
            this.american = !french && !british;
            this.components = dateComponents(options, this.american);
            if (
                !this.american &&
                this.components.month === 'numeric' &&
                this.components.day === 'numeric'
            ) {
                this.components.month = this.components.day = '2-digit';
            }
            this.dateStyle = options.dateStyle;
            this.timeStyle = options.timeStyle;
            this.format = value => joinParts(this.formatToParts(value));
        }

        resolvedOptions() {
            const base = {
                locale: this.locale,
                calendar: 'gregory',
                numberingSystem: 'latn',
                timeZone: 'UTC',
            };
            if (this.dateStyle || this.timeStyle) {
                if (this.dateStyle) base.dateStyle = this.dateStyle;
                if (this.timeStyle) {
                    base.timeStyle = this.timeStyle;
                    base.hourCycle = this.components.hourCycle;
                    base.hour12 = this.components.hour12;
                }
                return base;
            }
            return Object.assign(base, this.components);
        }

        formatToParts(input = Date.now()) {
            const date = new Date(Number(input));
            if (!Number.isFinite(date.getTime())) throw new RangeError('Invalid time value');
            const fields = this.components;
            const names = calendarNames[Number(this.french)];
            const result = [];
            const part = (type, value) => result.push({ type, value });
            const literal = value => result.push(textPart(value));
            const label = (index, style, full, short) =>
                style === 'short' ? short[index] : style === 'narrow' ? full[index][0] : full[index];
            const named = ['long', 'short', 'narrow'].includes(fields.month);
            const order = this.american ? ['month', 'day', 'year'] : ['day', 'month', 'year'];
            const month = date.getUTCMonth();
            const numbers = {
                year: date.getUTCFullYear(),
                month: month + 1,
                day: date.getUTCDate(),
                hour: date.getUTCHours(),
                minute: date.getUTCMinutes(),
                second: date.getUTCSeconds(),
            };
            if (numbers.year <= 0) numbers.year = 1 - numbers.year;
            const hour = numbers.hour;
            if (fields.hour12) numbers.hour = hour % 12 || 12;

            function number(key) {
                const value = String(numbers[key]);
                return fields[key] === '2-digit' ? value.padStart(2, '0').slice(-2) : value;
            }

            if (fields.weekday)
                part('weekday', label(date.getUTCDay(), fields.weekday, names.days, names.brief));
            let haveDate = false;
            for (const key of order) {
                if (!fields[key]) continue;
                if (haveDate)
                    literal(named ? (key === 'year' && this.american && fields.day ? ', ' : ' ') : '/');
                else if (fields.weekday) literal(this.french ? ' ' : ', ');
                part(
                    key,
                    key === 'month' && named
                        ? label(month, fields.month, names.months, names.short)
                        : number(key)
                );
                haveDate = true;
            }
            let haveTime = false;
            for (const key of ['hour', 'minute', 'second']) {
                if (!fields[key]) continue;
                if (haveTime) literal(':');
                else if (result.length) literal(this.french ? ' ' : ', ');
                part(key, number(key));
                haveTime = true;
            }
            if (fields.hour12) {
                literal(' ');
                part('dayPeriod', hour < 12 ? 'AM' : 'PM');
            }
            if (fields.timeZoneName) {
                literal(' ');
                part(
                    'timeZoneName',
                    fields.timeZoneName === 'short'
                        ? 'UTC'
                        : this.french
                          ? 'temps universel coordonné'
                          : 'Coordinated Universal Time'
                );
            }
            return result;
        }
    }
