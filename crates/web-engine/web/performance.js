    const documentTick = port.now();
    const documentEpoch = Date.now();
    const documentTime = () => Math.max(0, port.now() - documentTick);
    const navigationTimes = Object.create(null);
    const timelineToken = Symbol();

    function recordNavigation(name) {
        navigationTimes[name] ??= documentTime();
    }

    function performanceName(name) {
        const value = String(name);
        if (value.length > 256) throw new DOMException('Timing name is too long', 'QuotaExceededError');
        return value;
    }

    function timestamp(value) {
        const time = Number(value);
        if (!Number.isFinite(time) || time < 0) throw new TypeError('Invalid timestamp');
        return time;
    }

    function timingDetail(detail) {
        return detail == null ? null : cloneData(detail, 2048);
    }

    function timingEntries(entries, name, type) {
        const label = name === undefined ? null : String(name);
        const kind = type === undefined ? null : String(type);
        return entries
            .filter(
                entry =>
                    (label === null || entry.name === label) &&
                    (kind === null || entry.entryType === kind)
            )
            .sort((a, b) => a.startTime - b.startTime);
    }

    function installPerformance() {
        const entries = [];
        const timing = Object.create(null);
        const notify = performanceObservers(entries);
        const lifecycle = [
            'domInteractive',
            'domContentLoadedEventStart',
            'domContentLoadedEventEnd',
            'domComplete',
            'loadEventStart',
            'loadEventEnd',
        ];
        for (const key of lifecycle)
            Object.defineProperty(timing, key, {
                enumerable: true,
                get: () => (key in navigationTimes ? documentEpoch + navigationTimes[key] : 0),
            });
        for (const key of [
            'unloadEventStart',
            'unloadEventEnd',
            'redirectStart',
            'redirectEnd',
            'fetchStart',
            'domainLookupStart',
            'domainLookupEnd',
            'connectStart',
            'connectEnd',
            'secureConnectionStart',
            'requestStart',
            'responseStart',
            'responseEnd',
        ])
            timing[key] = 0;
        timing.navigationStart = timing.domLoading = documentEpoch;
        Object.freeze(timing);

        function publish(entry) {
            if (entries.length >= 65) entries.splice(1, 1);
            entries.push(entry);
            notify(entry);
            return entry;
        }

        function resolveTime(mark) {
            if (typeof mark !== 'string') return timestamp(mark);
            if (mark in timing) {
                if (!timing[mark]) throw new DOMException('Timing unavailable', 'InvalidAccessError');
                return timing[mark] - documentEpoch;
            }
            for (let i = entries.length - 1; i >= 0; --i) {
                const entry = entries[i];
                if (entry.entryType === 'mark' && entry.name === mark) return entry.startTime;
            }
            throw new DOMException('Unknown performance mark', 'SyntaxError');
        }

        function clear(type, name) {
            const label = name === undefined ? null : String(name);
            let kept = 0;
            for (const entry of entries)
                if (entry.entryType !== type || (label !== null && entry.name !== label))
                    entries[kept++] = entry;
            entries.length = kept;
        }

        class PerformanceEntry {
            constructor(token, name, entryType, startTime, duration) {
                if (token !== timelineToken) throw new TypeError('Illegal constructor');
                this.name = name;
                this.entryType = entryType;
                this.startTime = startTime;
                if (duration !== undefined) this.duration = duration;
            }

            toJSON() {
                return { ...this };
            }
        }

        class PerformanceNavigationTiming extends PerformanceEntry {
            constructor(token) {
                super(token, page.baseURL, 'navigation', 0);
                this.type = 'navigate';
                this.initiatorType = 'navigation';
                this.redirectCount = 0;
                for (const name of lifecycle)
                    Object.defineProperty(this, name, {
                        enumerable: true,
                        get: () => navigationTimes[name] ?? 0,
                    });
                Object.defineProperty(this, 'duration', {
                    enumerable: true,
                    get: () => this.loadEventEnd,
                });
                Object.freeze(this);
            }
        }

        class PerformanceMark extends PerformanceEntry {
            constructor(name, options) {
                if (arguments.length === 0) throw new TypeError('Missing mark name');
                name = performanceName(name);
                if (name in timing) throw new DOMException('Reserved timing name', 'SyntaxError');
                const time = options?.startTime;
                super(
                    timelineToken,
                    name,
                    'mark',
                    time === undefined ? documentTime() : timestamp(time),
                    0
                );
                this.detail = timingDetail(options?.detail);
                Object.freeze(this);
            }
        }

        class PerformanceMeasure extends PerformanceEntry {
            constructor(token, name, start, end, detail) {
                super(token, name, 'measure', start, end - start);
                this.detail = timingDetail(detail);
                Object.freeze(this);
            }
        }

        class Performance extends EventTarget {
            constructor(token) {
                super();
                if (token !== timelineToken) throw new TypeError('Illegal constructor');
            }

            get timeOrigin() {
                return documentEpoch;
            }

            get timing() {
                return timing;
            }

            now() {
                return documentTime();
            }

            mark(name, options) {
                if (arguments.length === 0) throw new TypeError('Missing mark name');
                return publish(new PerformanceMark(name, options));
            }

            measure(name, options, endMark) {
                if (arguments.length === 0) throw new TypeError('Missing measure name');
                name = performanceName(name);
                const object = options !== null && typeof options === 'object';
                const { start, end, duration, detail } = object ? options : {};
                const hasStart = start !== undefined;
                const hasEnd = end !== undefined;
                const hasDuration = duration !== undefined;
                if (hasStart || hasEnd || hasDuration || detail !== undefined) {
                    if (
                        endMark !== undefined ||
                        (!hasStart && !hasEnd) ||
                        (hasStart && hasEnd && hasDuration)
                    )
                        throw new TypeError('Invalid measure options');
                }
                const span = hasDuration ? timestamp(duration) : null;
                const from = hasStart
                    ? resolveTime(start)
                    : options != null && !object
                      ? resolveTime(String(options))
                      : null;
                const to =
                    endMark !== undefined
                        ? resolveTime(String(endMark))
                        : hasEnd
                          ? resolveTime(end)
                          : hasDuration
                            ? from + span
                            : documentTime();
                const begin = from ?? (hasDuration ? to - span : 0);
                return publish(new PerformanceMeasure(timelineToken, name, begin, to, detail));
            }

            getEntries() {
                return timingEntries(entries);
            }

            getEntriesByType(type) {
                return timingEntries(entries, undefined, String(type));
            }

            getEntriesByName(name, type) {
                return timingEntries(entries, String(name), type);
            }

            clearMarks(name) {
                clear('mark', name);
            }

            clearMeasures(name) {
                clear('measure', name);
            }

            toJSON() {
                return { timeOrigin: documentEpoch, timing: { ...timing } };
            }
        }

        const navigation = new PerformanceNavigationTiming(timelineToken);
        entries.push(navigation);
        for (const cls of [
            Performance,
            PerformanceEntry,
            PerformanceNavigationTiming,
            PerformanceMark,
            PerformanceMeasure,
        ])
            define(cls.name, cls);
        define('performance', new Performance(timelineToken));
        return () => notify(navigation);
    }
