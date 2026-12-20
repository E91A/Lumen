    class Event {
        constructor(type, options = {}) {
            this.type = String(type);
            this.bubbles = !!options.bubbles;
            this.cancelable = !!options.cancelable;
            this.target = null;
            this.currentTarget = null;
            this.eventPhase = 0;
            this.composed = !!options.composed;
            this.timeStamp = documentTime();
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

    class UIEvent extends Event {
        constructor(type, options = {}) {
            super(type, options);
            this.detail = options.detail | 0;
            this.view = options.view ?? null;
        }
    }

    class FocusEvent extends UIEvent {
        constructor(type, options = {}) {
            super(type, options);
            this.relatedTarget = options.relatedTarget ?? null;
        }
    }

    class InputEvent extends UIEvent {
        constructor(type, opt = {}) {
            super(type, opt);
            this.data = opt.data ?? null;
            this.inputType = String(opt.inputType ?? '');
            this.isComposing = !!opt.isComposing;
            this.dataTransfer = opt.dataTransfer ?? null;
        }

        getTargetRanges() {
            return [];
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
            this.data = Object.hasOwn(options, 'data') ? options.data : null;
            this.origin = String(options.origin ?? '');
            this.lastEventId = String(options.lastEventId ?? '');
            this.source = options.source ?? null;
            this.ports = Object.freeze(arrayFrom(options.ports || []));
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
            this.ports = Object.freeze(arrayFrom(ports));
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
            if (route.related) event.relatedTarget = route.related.get(source);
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
                if (path.related) event.relatedTarget = path.related.get(path.at(-1));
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

    function listens(e) {
        if (e.onclick || e.onpointerdown || e.onmousedown || e.onpointerup || e.onmouseup) return true;
        const list = handlers.get(e);
        return !!(
            list &&
            (list.get('click')?.length ||
                list.get('pointerdown')?.length ||
                list.get('mousedown')?.length ||
                list.get('pointerup')?.length ||
                list.get('mouseup')?.length)
        );
    }

    for (const name of ['addEventListener', 'removeEventListener', 'dispatchEvent'])
        define(name, EventTarget.prototype[name].bind(globalThis));
    for (const cls of [Event, EventTarget, UIEvent, FocusEvent, InputEvent, CustomEvent, MessageEvent])
        define(cls.name, cls);

    define(
        'console',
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
                'trace',
                'group',
                'groupEnd',
                'groupCollapsed',
                'count',
                'countReset',
                'dirxml',
                'timeLog',
            ].map(k => [k, () => undefined])
        )
    );
