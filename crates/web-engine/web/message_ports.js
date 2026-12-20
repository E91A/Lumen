    const ports = new WeakMap();
    let channels = 0;
    const token = {};

    function portState(port) {
        const state = ports.get(port);
        if (!state) throw new TypeError('Expected a message port');
        return state;
    }

    function dispatchNext(port, state) {
        if (!state.started || state.pending || !state.queue.length) return;
        state.pending = later(
            () => {
                state.pending = 0;
                const event = new MessageEvent('message', { data: state.queue.shift() });
                port.dispatchEvent(event);
                dispatchNext(port, state);
            },
            1,
            false,
            []
        );
        if (!state.pending) throw new DOMException('Message queue is full', 'QuotaExceededError');
    }

    class MessagePort extends EventTarget {
        constructor(key) {
            super();
            if (key !== token) throw new TypeError('Illegal constructor');
            ports.set(this, { peer: null, queue: [], started: false, pending: 0, handler: null });
            noncopyable.add(this);
        }

        get onmessage() {
            return portState(this).handler;
        }

        set onmessage(handler) {
            const state = portState(this);
            state.handler = typeof handler === 'function' ? handler : null;
            if (state.handler) this.start();
        }

        start() {
            const state = portState(this);
            state.started = true;
            dispatchNext(this, state);
        }

        close() {
            const state = portState(this);
            if (!state.peer) return;
            portState(state.peer).peer = null;
            state.peer = null;
            channels--;
        }

        postMessage(value, options = {}) {
            if (!arguments.length) throw new TypeError('Expected a message');
            if (options?.length || options?.transfer?.length)
                throw new DOMException('Transfer unavailable', 'DataCloneError');
            const state = portState(this);
            const data = cloneData(value);
            const peer = state.peer;
            if (!peer) return;
            const target = portState(peer);
            if (target.queue.length >= 16)
                throw new DOMException('Message queue is full', 'QuotaExceededError');
            target.queue.push(data);
            try {
                dispatchNext(peer, target);
            } catch (error) {
                target.queue.pop();
                throw error;
            }
        }

        get [Symbol.toStringTag]() {
            return 'MessagePort';
        }
    }

    class MessageChannel {
        constructor() {
            if (channels >= 32)
                throw new DOMException('Too many message channels', 'QuotaExceededError');
            const port1 = new MessagePort(token);
            const port2 = new MessagePort(token);
            portState(port1).peer = port2;
            portState(port2).peer = port1;
            Object.defineProperties(this, {
                port1: { value: port1, enumerable: true },
                port2: { value: port2, enumerable: true },
            });
            channels++;
        }

        get [Symbol.toStringTag]() {
            return 'MessageChannel';
        }
    }
