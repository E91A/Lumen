    class Event {
        constructor(type, options = {}) {
            this.type = String(type);
            this.bubbles = !!options.bubbles;
            this.cancelable = !!options.cancelable;
            this.target = null;
            this.currentTarget = null;
            this.eventPhase = 0;
            this.composed = !!options.composed;
            this.timeStamp = port.now();
            this.isTrusted = false;
            this.defaultPrevented = false;
        }

        initEvent(type, bubbles = false, cancelable = false) {
            if (dispatching.has(this)) return;
            this.type = String(type);
            this.bubbles = !!bubbles;
            this.cancelable = !!cancelable;
            this.isTrusted = false;
            this.stopped = this.immediate = this.defaultPrevented = false;
            this.target = null;
        }

        stopPropagation() {
            this.stopped = true;
        }

        stopImmediatePropagation() {
            this.stopped = this.immediate = true;
        }

        get cancelBubble() {
            return !!this.stopped;
        }

        set cancelBubble(v) {
            if (v) this.stopPropagation();
        }

        get returnValue() {
            return !this.defaultPrevented;
        }

        set returnValue(v) {
            if (!v) this.preventDefault();
        }

        composedPath() {
            const path = dispatching.get(this);
            if (!path) return [];
            if (!path.hidden) return path.slice();
            const access = path.hidden.get(path.listener) || [];
            return path.filter(node => path.hidden.get(node).every(root => access.includes(root)));
        }

        preventDefault() {
            if (this.cancelable && !this._passive) this.defaultPrevented = true;
        }
    }
    class MouseEvent extends Event {
        constructor(type, opt = {}) {
            super(type, opt);
            this.button = opt.button || 0;
        }
    }
    class KeyboardEvent extends Event {
        constructor(type, opt = {}) {
            super(type, opt);
            this.key = opt.key || '';
            this.shiftKey = !!opt.shiftKey;
            this.ctrlKey = !!opt.ctrlKey;
            this.altKey = !!opt.altKey;
        }
    }
    class InputEvent extends Event {
        constructor(type, opt = {}) {
            super(type, opt);
            this.data = opt.data ?? null;
            this.inputType = opt.inputType || '';
        }
    }
    class CustomEvent extends Event {
        constructor(type, opt = {}) {
            super(type, opt);
            this.detail = opt.detail ?? null;
        }

        initCustomEvent(type, bubbles, cancelable, detail = null) {
            if (dispatching.has(this)) return;
            this.initEvent(type, bubbles, cancelable);
            this.detail = detail;
        }
    }
    class MessageEvent extends Event {
        constructor(type, options = {}) {
            super(type, options);
            this.data = options.data ?? null;
            this.origin = String(options.origin ?? '');
            this.lastEventId = String(options.lastEventId ?? '');
            this.source = options.source ?? null;
            this.ports = Object.freeze(Array.from(options.ports || []));
        }

        initMessageEvent(
            type,
            bubbles,
            cancelable,
            data = null,
            origin = '',
            id = '',
            source = null,
            ports = []
        ) {
            if (dispatching.has(this)) return;
            this.initEvent(type, bubbles, cancelable);
            this.data = data;
            this.origin = String(origin);
            this.lastEventId = String(id);
            this.source = source;
            this.ports = Object.freeze(Array.from(ports));
        }
    }

    const handlers = new WeakMap();
    const dispatching = new WeakMap();
    const flags = { NONE: 0, CAPTURING_PHASE: 1, AT_TARGET: 2, BUBBLING_PHASE: 3 };
    Object.assign(Event, flags);
    Object.assign(Event.prototype, flags);

    function captureOption(options) {
        return typeof options === 'boolean' ? options : !!options?.capture;
    }

    function invoke(source, event, capture, phase) {
        event.currentTarget = source;
        const route = dispatching.get(event);
        if (route?.targets) {
            route.listener = source;
            event.target = route.targets.get(source);
            if (source === event.target) phase = 2;
        }
        event.eventPhase = phase;
        const entries = handlers.get(source)?.get(event.type);
        if (entries)
            for (const listener of [...entries]) {
                if (listener.capture !== capture || listener.removed) continue;
                const { fn, once, passive } = listener;
                if (once)
                    EventTarget.prototype.removeEventListener.call(source, event.type, fn, capture);
                event._passive = passive;
                attempt(() =>
                    typeof fn === 'function' ? fn.call(source, event) : fn.handleEvent(event)
                );
                event._passive = false;
                if (event.immediate) return;
            }
        if (!capture) {
            const direct = source['on' + event.type];
            if (typeof direct === 'function' && attempt(() => direct.call(source, event)) === false)
                event.preventDefault();
        }
    }

    class EventTarget {
        addEventListener(type, fn, options = {}) {
            if (typeof fn !== 'function' && typeof fn?.handleEvent !== 'function') return;
            const name = String(type),
                capture = captureOption(options);
            if (options?.signal?.aborted) return;
            if (!handlers.has(this)) handlers.set(this, new Map());
            const table = handlers.get(this);
            if (!table.has(name)) table.set(name, []);
            const entries = table.get(name);
            if (entries.length >= 48 || entries.some(l => l.fn === fn && l.capture === capture)) return;
            const signal = options?.signal;
            const listener = {
                fn,
                once: !!options?.once,
                passive: !!options?.passive,
                capture,
                signal,
            };
            entries.push(listener);
            if (signal && typeof signal.addEventListener === 'function') {
                listener.dispose = () => this.removeEventListener(name, fn, capture);
                signal.addEventListener('abort', listener.dispose, { once: true });
            }
        }

        removeEventListener(type, fn, options = {}) {
            const name = String(type),
                capture = captureOption(options);
            const table = handlers.get(this);
            const entries = table?.get(name);
            const index = entries?.findIndex(l => l.fn === fn && l.capture === capture) ?? -1;
            if (index < 0) return;
            const listener = entries[index];
            listener.removed = true;
            entries.splice(index, 1);
            if (!entries.length) table.delete(name);
            if (listener.dispose) listener.signal.removeEventListener('abort', listener.dispose);
        }

        dispatchEvent(event) {
            if (!(event instanceof Event)) throw new TypeError('An Event is required');
            if (dispatching.has(event) || !event.type) throw new Error('Invalid event state');
            event.target = this;

            const path = shadowCount && this instanceof Node ? componentPath(this, event) : [this];
            let source = this;
            for (let i = 0; !path.targets && i < LIMIT.depth + 3; ++i) {
                source =
                    source === document ? globalThis : source === globalThis ? null : source.parentNode;
                if (!source) break;
                path.push(source);
            }
            dispatching.set(event, path);
            try {
                for (let i = path.length - 1; i > 0 && !event.stopped; --i)
                    invoke(path[i], event, true, 1);
                if (!event.stopped) {
                    invoke(this, event, true, 2);
                    if (!event.immediate) invoke(this, event, false, 2);
                }
                if (event.bubbles || path.targets)
                    for (let i = 1; i < path.length && !event.stopped; ++i)
                        if (event.bubbles || path.targets.get(path[i]) === path[i])
                            invoke(path[i], event, false, 3);
                return !event.defaultPrevented;
            } finally {
                if (path.targets) event.target = path.targets.get(path.at(-1));
                dispatching.delete(event);
                event.eventPhase = 0;
                event.currentTarget = null;
                event.stopped = event.immediate = false;
            }
        }
    }
    class AbortSignal extends EventTarget {
        constructor() {
            super();
            this.aborted = false;
            this.reason = undefined;
        }

        throwIfAborted() {
            if (this.aborted) throw this.reason;
        }

        static abort(reason) {
            const controller = new AbortController();
            controller.abort(reason);
            return controller.signal;
        }

        static timeout(ms) {
            const controller = new AbortController();
            later(
                () => controller.abort(Object.assign(new Error('Timed out'), { name: 'TimeoutError' })),
                ms,
                false,
                []
            );
            return controller.signal;
        }
    }
    class AbortController {
        constructor() {
            this.signal = new AbortSignal();
        }

        abort(reason) {
            if (this.signal.aborted) return;
            this.signal.aborted = true;
            this.signal.reason =
                reason === undefined
                    ? Object.assign(new Error('Aborted'), { name: 'AbortError' })
                    : reason;
            this.signal.dispatchEvent(new Event('abort'));
        }
    }
    define('AbortController', AbortController);
    define('AbortSignal', AbortSignal);
    const listens = e => !!(e.onclick || handlers.get(e)?.get('click')?.length);
    for (const name of ['addEventListener', 'removeEventListener', 'dispatchEvent'])
        define(name, EventTarget.prototype[name].bind(globalThis));
    for (const cls of [
        Event,
        EventTarget,
        MouseEvent,
        KeyboardEvent,
        InputEvent,
        CustomEvent,
        MessageEvent,
    ])
        define(cls.name, cls);

    const timers = new Map();
    let lastTimer = 0;

    function later(fn, ms, repeat, args) {
        if (typeof fn !== 'function' || timers.size >= LIMIT.timers) return 0;
        const id = ++lastTimer;
        const delay = clamp(ms, 1, 3600000);
        timers.set(id, { fn, args, due: port.now() + delay, repeat: repeat ? delay : 0 });
        return id;
    }

    function runTimers() {
        const now = port.now();
        if (summaryDeadline && now >= summaryDeadline) dirty();
        for (const [id, timer] of [...timers]) {
            if (timer.due > now || !timers.has(id)) continue;
            if (timer.repeat) timer.due = now + timer.repeat;
            else timers.delete(id);
            attempt(() => timer.fn(...timer.args));
        }
    }

    let paintDeadline = 0;

    function deferPaint(delay) {
        if (!paintDeadline) paintDeadline = port.now() + delay;
    }

    function armTimers() {
        if (!timers.size && !paintDeadline && !summaryDeadline) {
            port.schedule(0);
            return;
        }
        let next = Math.min(paintDeadline || Infinity, summaryDeadline || Infinity);
        for (const timer of timers.values()) next = Math.min(next, timer.due);
        port.schedule(Math.max(1, Math.ceil(next - port.now())));
    }

    define('setTimeout', (fn, delay = 0, ...args) => later(fn, delay, false, args));
    define('setInterval', (fn, delay = 0, ...args) => later(fn, delay, true, args));
    define('requestAnimationFrame', fn => later(() => fn(port.now()), 16, false, []));
    for (const name of ['clearTimeout', 'clearInterval', 'cancelAnimationFrame'])
        define(name, id => {
            timers.delete(Number(id));
        });
    define('queueMicrotask', fn => Promise.resolve().then(fn));
    define('performance', Object.freeze({ now: () => port.now() }));
    define(
        'console',
        Object.freeze(
            Object.fromEntries(
                [
                    'log',
                    'info',
                    'dir',
                    'debug',
                    'warn',
                    'error',
                    'table',
                    'time',
                    'timeEnd',
                    'clear',
                    'assert',
                ].map(k => [k, () => undefined])
            )
        )
    );
