    const scope = globalThis;
    const clock = port.now;
    const started = clock();
    const listeners = new Map();
    const timers = new Map();
    let closed = false,
        timerId = 0;

    function define(name, value) {
        Object.defineProperty(globalThis, name, {
            value,
            writable: true,
            configurable: true,
            enumerable: true,
        });
    }

    function addEventListener(type, callback, options) {
        if (typeof callback !== 'function' && typeof callback?.handleEvent !== 'function') return;
        const key = String(type);
        if (!listeners.has(key)) {
            if (listeners.size >= 16) throw new RangeError('Listener limit reached');
            listeners.set(key, new Map());
        }
        const entries = listeners.get(key);
        if (entries.has(callback)) return;
        if (entries.size >= 32) throw new RangeError('Listener limit reached');
        entries.set(callback, !!options?.once);
    }

    function removeEventListener(type, callback) {
        listeners.get(String(type))?.delete(callback);
    }

    class MessageEvent {
        constructor(type, options = {}) {
            this.type = String(type);
            this.data = options.data;
            this.target = this.currentTarget = scope;
            this.origin = '';
            this.source = null;
            this.ports = [];
        }

        get [Symbol.toStringTag]() {
            return 'MessageEvent';
        }
    }

    function deliver(value) {
        const event = new MessageEvent('message', { data: value });
        const entries = listeners.get('message');
        if (entries) {
            for (const [callback, once] of [...entries]) {
                if (!entries.has(callback)) continue;
                if (once) entries.delete(callback);
                if (typeof callback === 'function') callback.call(scope, event);
                else callback.handleEvent(event);
            }
        }
        if (typeof scope.onmessage === 'function') scope.onmessage(event);
    }

    function schedule(callback, ms, repeat, args) {
        if (typeof callback !== 'function') throw new TypeError('Expected a callback');
        const delay = Math.min(3600000, Math.max(4, Number(ms) || 0));
        if (timers.size >= 16) throw new RangeError('Timer limit reached');
        const id = ++timerId;
        timers.set(id, { callback, due: clock() + delay, repeat: repeat ? delay : 0, args });
        return id;
    }

    function cancel(id) {
        timers.delete(Number(id));
    }

    function runTimer() {
        const now = clock();
        let next;
        for (const [id, timer] of timers) {
            if (timer.due <= now && (!next || timer.due < next.timer.due)) next = { id, timer };
        }
        if (!next) return;
        const { id, timer } = next;
        if (timer.repeat) timer.due = now + timer.repeat;
        else timers.delete(id);
        timer.callback.apply(scope, timer.args);
    }

    function postMessage(value, options = {}) {
        if (!arguments.length) throw new TypeError('Expected a message');
        if (closed) return;
        if (options?.length || options?.transfer?.length || !port.send(value)) {
            const error = new Error('Unsupported or oversized message');
            error.name = 'DataCloneError';
            throw error;
        }
    }

    define('self', scope);
    define('name', port.name);
    define('origin', port.origin);
    define(
        'location',
        Object.freeze({
            href: port.url,
            origin: port.origin,
            protocol: 'blob:',
            toString: () => port.url,
        })
    );
    define(
        'navigator',
        Object.freeze({
            language: port.language,
            languages: Object.freeze(
                port.language === 'fr-FR' ? ['fr-FR', 'fr', 'en'] : ['en-US', 'en']
            ),
            userAgent: 'Lumen/0.1',
            hardwareConcurrency: 1,
        })
    );
    define('MessageEvent', MessageEvent);
    define('addEventListener', addEventListener);
    define('removeEventListener', removeEventListener);
    define('postMessage', postMessage);
    define('onmessage', null);
    define('close', () => {
        closed = true;
        timers.clear();
        port.close();
    });
    define('performance', Object.freeze({ now: () => clock() - started, timeOrigin: Date.now() }));
    define('setTimeout', (callback, ms, ...args) => schedule(callback, ms, false, args));
    define('setInterval', (callback, ms, ...args) => schedule(callback, ms, true, args));
    define('clearTimeout', cancel);
    define('clearInterval', cancel);
    define('queueMicrotask', fn => Promise.resolve().then(fn));
    define(
        'console',
        Object.freeze(
            Object.fromEntries(
                ['log', 'info', 'warn', 'error', 'debug', 'trace'].map(name => [name, () => {}])
            )
        )
    );
    delete scope.SharedArrayBuffer;
    delete scope.Atomics;

    return (mode, value) => {
        if (mode === 0) runTimer();
        if (mode === 1) deliver(value);
        let due = Infinity;
        for (const timer of timers.values()) due = Math.min(due, timer.due);
        return due === Infinity ? -1 : Math.max(1, Math.ceil(due - clock()));
    };
