    const activeWorkers = new WeakMap();
    let live = 0,
        created = 0;

    function retire(worker, state) {
        if (state.stopped) return;
        state.stopped = true;
        activeWorkers.delete(worker);
        live--;
        state.source = null;
        state.messages.length = 0;
        if (state.timer) timers.delete(state.timer);
        if (state.id) stop(state.id);
    }

    function fail(worker, state) {
        if (state.stopped) return;
        retire(worker, state);
        worker.dispatchEvent(new Event('error', { cancelable: true }));
    }

    function scheduleWorker(worker, state, delay) {
        if (state.stopped || state.timer || delay < 0) return;
        state.timer = later(() => pump(worker, state), delay, false, []);
        if (!state.timer) {
            retire(worker, state);
            throw new DOMException('The worker queue is full', 'QuotaExceededError');
        }
    }

    function pump(worker, state) {
        if (state.stopped) return;
        state.timer = 0;
        try {
            let frame;
            if (!state.id) {
                frame = open(state.source, state.url, state.name, page.language, page.location.origin);
                state.source = null;
            } else if (state.messages.length) {
                frame = step(state.id, state.messages.shift());
            } else frame = step(state.id);
            if (!frame) return fail(worker, state);
            state.id = frame[0];
            for (let i = 3; i < frame.length && !state.stopped; ++i)
                worker.dispatchEvent(new MessageEvent('message', { data: frame[i] }));
            if (frame[2]) retire(worker, state);
            else scheduleWorker(worker, state, state.messages.length ? 1 : frame[1]);
        } catch (_) {
            fail(worker, state);
        }
    }

    class Worker extends EventTarget {
        constructor(url, options = {}) {
            super();
            if (!arguments.length) throw new TypeError('Expected a worker URL');
            const address = String(url);
            const name = String(options?.name ?? '');
            const type = String(options?.type ?? 'classic');
            const record = objectURLs.get(address);
            if (!permitted() || !record || !address.startsWith('blob:'))
                throw new DOMException('The worker is not allowed', 'SecurityError');
            if (type !== 'classic')
                throw new DOMException('Module workers are unavailable', 'NotSupportedError');
            if (!/^(?:text|application)\/javascript(?:\s*;\s*charset\s*=\s*utf-8)?$/.test(record.type))
                throw new DOMException('Expected a JavaScript blob', 'SecurityError');
            if (name.length > 128 || live >= 2 || created >= 12)
                throw new DOMException('Worker limit reached', 'QuotaExceededError');
            const source =
                typeof record.content === 'string'
                    ? record.content
                    : new TextDecoder('utf-8', { fatal: true }).decode(record.content);
            const state = {
                id: 0,
                name,
                url: address,
                source,
                timer: 0,
                stopped: false,
                messages: [],
            };
            noncopyable.add(this);
            activeWorkers.set(this, state);
            live++;
            created++;
            scheduleWorker(this, state, 1);
        }

        postMessage(value, options = {}) {
            if (!arguments.length) throw new TypeError('Expected a message');
            if (options?.length || options?.transfer?.length)
                throw new DOMException('Transfer unavailable', 'DataCloneError');
            const state = activeWorkers.get(this);
            if (!state) return;
            const data = cloneData(value, 32768, false);
            if (state.stopped) return;
            if (state.messages.length >= 8)
                throw new DOMException('The worker queue is full', 'QuotaExceededError');
            state.messages.push(data);
            if (state.id && state.messages.length === 1 && state.timer) {
                timers.delete(state.timer);
                state.timer = 0;
            }
            scheduleWorker(this, state, 1);
        }

        terminate() {
            const state = activeWorkers.get(this);
            if (state) retire(this, state);
        }

        get [Symbol.toStringTag]() {
            return 'Worker';
        }
    }
