    const animatedProperties =
        /^(?:opacity|(?:background-|border-)?color|visibility|transform|translate|scale|rotate|clip-path|(?:min-|max-)?(?:width|height)|top|right|bottom|left|(?:padding|margin)(?:-(?:top|right|bottom|left))?|border-radius|font-size|letter-spacing|line-height)$/;
    const frameNumbers = /-?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/g;

    function frameValue(name, from, to, at) {
        if (at <= 0 || from === to) return from;
        if (at >= 1) return to;
        if (name.endsWith('color'))
            return 'color-mix(in srgb, ' + from + ', ' + to + ' ' + at * 100 + '%)';
        if (from.replace(frameNumbers, '#') === to.replace(frameNumbers, '#')) {
            const values = to.match(frameNumbers) || [];
            let i = 0;
            return from.replace(frameNumbers, start => {
                const value = Number(start) * (1 - at) + Number(values[i++]) * at;
                return String(Math.round(value * 10000) / 10000);
            });
        }
        return at < 0.5 ? from : to;
    }

    function keyframeTracks(input) {
        const tracks = new Map();
        let size = 0;

        function add(property, offset, raw) {
            if (raw == null || !animatedProperties.test(property)) return;
            const value = String(raw).trim();
            if (!value || /!important|url\s*\(/i.test(value)) return;
            size += 32 + value.length;
            if (size > 32768 || value.length > 512)
                throw new DOMException('Keyframe data is too large', 'QuotaExceededError');
            if (!tracks.has(property)) tracks.set(property, []);
            tracks.get(property).push({ offset, value });
        }

        function offsets(list) {
            if (list.length > 256) throw new DOMException('Too many keyframes', 'QuotaExceededError');
            if (!list.length) return list;
            const last = list.length - 1;
            list[last] ??= 1;
            list[0] ??= 0;
            let previous = 0;
            for (let i = 0; i <= last; i++) {
                if (list[i] == null) continue;
                const end = Number(list[i]);
                const start = i ? list[previous] : 0;
                if (!(end >= start && end <= 1)) throw new TypeError('Invalid keyframe offset');
                list[i] = end;
                for (let j = previous + 1; j < i; j++)
                    list[j] = start + ((end - start) * (j - previous)) / (i - previous);
                previous = i;
            }
            return list;
        }

        if (Array.isArray(input)) {
            if (input.length > 256) throw new DOMException('Too many keyframes', 'QuotaExceededError');
            const times = offsets(input.map(frame => frame?.offset));
            for (let i = 0; i < input.length; i++) {
                const frame = input[i];
                for (const key of Object.keys(frame || {}))
                    add(propertyName(key), times[i], frame[key]);
            }
        } else if (input != null) {
            for (const key of Object.keys(input)) {
                const property = propertyName(key);
                if (!animatedProperties.test(property)) continue;
                const values = Array.isArray(input[key]) ? input[key] : [input[key]];
                if (values.length > 256)
                    throw new DOMException('Too many keyframes', 'QuotaExceededError');
                const times = offsets(values.map((_, i) => input.offset?.[i]));
                for (let i = 0; i < values.length; i++) add(property, times[i], values[i]);
            }
        }
        return tracks;
    }

    function sampleTrack(property, frames, progress, base) {
        const initial = base ?? (property === 'opacity' ? '1' : '');
        let left = { offset: 0, value: initial };
        let right = { offset: 1, value: initial };
        for (const frame of frames) {
            if (frame.offset > progress) {
                right = frame;
                break;
            }
            left = frame;
        }
        if (left.offset === right.offset) return left.value;
        const t = (progress - left.offset) / (right.offset - left.offset);
        return frameValue(property, left.value, right.value, t);
    }

    const keyframeData = new WeakMap();

    class KeyframeEffect {
        constructor(target, frames, options = {}) {
            if (!(target instanceof Element)) throw new TypeError('Expected an Element');
            const params = typeof options === 'number' ? { duration: options } : options || {};
            const duration = params.duration === 'auto' ? 0 : Number(params.duration ?? 0);
            const iterations = Number(params.iterations ?? 1);
            if (!(duration >= 0 && iterations >= 0)) throw new TypeError('Invalid duration');
            const timing = Object.freeze({
                duration: clamp(duration, 0, 3600000),
                delay: clamp(params.delay, -3600000, 3600000),
                endDelay: clamp(params.endDelay, -3600000, 3600000),
                iterations: clamp(iterations, 0, 1000),
                fill: String(params.fill ?? 'auto'),
                direction: String(params.direction ?? 'normal'),
                easing: String(params.easing ?? 'linear'),
            });
            const activeDuration = Math.min(timing.duration * timing.iterations, 3600000);
            const endTime = clamp(timing.delay + activeDuration + timing.endDelay, 0, 3600000);
            keyframeData.set(this, { tracks: keyframeTracks(frames), timing, activeDuration, endTime });
            Object.defineProperty(this, 'target', { value: target, enumerable: true });
        }

        getTiming() {
            return { ...keyframeData.get(this).timing };
        }

        getComputedTiming() {
            const { timing, activeDuration, endTime, owner } = keyframeData.get(this);
            const localTime = owner?.currentTime ?? null;
            const time = localTime - timing.delay;
            let progress = null;
            let currentIteration = null;
            if (
                localTime != null &&
                (time >= 0 || ['backwards', 'both'].includes(timing.fill)) &&
                (time < activeDuration || ['forwards', 'both'].includes(timing.fill))
            ) {
                const total = timing.duration
                    ? clamp(time / timing.duration, 0, timing.iterations)
                    : time < 0
                      ? 0
                      : timing.iterations;
                currentIteration = Math.floor(total);
                progress = total - currentIteration;
                if (progress === 0 && total > 0 && time >= activeDuration) {
                    currentIteration--;
                    progress = 1;
                }
                const alternate = timing.direction.startsWith('alternate') && currentIteration % 2;
                if (timing.direction.endsWith('reverse') !== !!alternate) progress = 1 - progress;
            }
            return { ...timing, activeDuration, endTime, localTime, progress, currentIteration };
        }

        getKeyframes() {
            const keys = new Map();
            for (const [name, frames] of keyframeData.get(this).tracks) {
                for (const { offset, value } of frames) {
                    if (!keys.has(offset)) keys.set(offset, { offset, computedOffset: offset });
                    keys.get(offset)[camel(name)] = value;
                }
            }
            return [...keys.values()].sort((a, b) => a.offset - b.offset);
        }
    }

    define('KeyframeEffect', KeyframeEffect);
