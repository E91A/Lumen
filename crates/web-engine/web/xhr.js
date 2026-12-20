    const xhrState = new WeakMap();

    class ProgressEvent extends Event {
        constructor(type, options = {}) {
            super(type, options);
            this.lengthComputable = !!options.lengthComputable;
            this.loaded = Math.max(0, Math.trunc(Number(options.loaded) || 0));
            this.total = Math.max(0, Math.trunc(Number(options.total) || 0));
        }
    }

    function xhrProgress(target, type, bytes = 0) {
        target.dispatchEvent(
            new ProgressEvent(type, { lengthComputable: bytes > 0, loaded: bytes, total: bytes })
        );
    }

    function xhrReady(target, state, ready) {
        state.ready = ready;
        target.dispatchEvent(new Event('readystatechange'));
        return state === xhrState.get(target) && state.ready === ready;
    }

    function xhrCancel(state) {
        timers.delete(state.timer);
        const controller = state.controller;
        state.controller = null;
        controller?.abort();
    }

    function xhrError(target, state, type) {
        if (state !== xhrState.get(target) || !state.controller) return;
        xhrCancel(state);
        state.reply = null;
        state.body = null;
        if (!xhrReady(target, state, 4)) return;
        xhrProgress(target, type);
        if (state === xhrState.get(target)) xhrProgress(target, 'loadend');
    }

    function xhrDeadline(target, state) {
        timers.delete(state.timer);
        if (!state.timeout || !state.controller) return;
        const remaining = state.started + state.timeout - now();
        state.timer = later(() => xhrError(target, state, 'timeout'), remaining, false, []);
        if (!state.timer) xhrError(target, state, 'error');
    }

    function xhrBytes(text) {
        if (/^[\x00-\x7f]*$/.test(text)) return text.length;
        let size = 0;
        for (const character of text) {
            const code = character.codePointAt(0);
            size += code < 128 ? 1 : code < 2048 ? 2 : code < 65536 ? 3 : 4;
        }
        return size;
    }

    async function xhrReceive(target, state, reply) {
        if (state !== xhrState.get(target) || !state.controller) return;
        if (state.timeout && now() - state.started >= state.timeout) {
            xhrError(target, state, 'timeout');
            return;
        }
        state.reply = {
            status: reply.status,
            statusText: reply.statusText,
            headers: reply.headers,
            url: reply.url,
        };
        if (!xhrReady(target, state, 2)) return;
        const data = responseBodies.get(reply).value;
        const size = blobData.get(data)?.content.length ?? xhrBytes(data);
        let body;
        switch (state.type) {
            case 'json': {
                const text = await reply.text();
                body = attempt(() => parseJSON(text)) ?? null;
                break;
            }
            case 'blob':
                body = await reply.blob();
                break;
            case 'arraybuffer':
                body = await reply.arrayBuffer();
                break;
            default:
                body = await reply.text();
        }
        if (state !== xhrState.get(target) || !state.controller) return;
        state.body = body;
        if (size) {
            if (!xhrReady(target, state, 3)) return;
            xhrProgress(target, 'progress', size);
            if (state !== xhrState.get(target) || !state.controller) return;
        }
        timers.delete(state.timer);
        state.controller = null;
        if (!xhrReady(target, state, 4)) return;
        xhrProgress(target, 'load', size);
        if (state === xhrState.get(target)) xhrProgress(target, 'loadend', size);
    }

    class XMLHttpRequestEventTarget extends EventTarget {}
    class XMLHttpRequest extends XMLHttpRequestEventTarget {
        constructor() {
            super();
            xhrState.set(this, { ready: 0, type: '', timeout: 0 });
        }

        get readyState() {
            return xhrState.get(this).ready;
        }

        get status() {
            return xhrState.get(this).reply?.status ?? 0;
        }

        get statusText() {
            return xhrState.get(this).reply?.statusText ?? '';
        }

        get responseURL() {
            return xhrState.get(this).reply?.url ?? '';
        }

        get responseType() {
            return xhrState.get(this).type;
        }

        set responseType(value) {
            const state = xhrState.get(this);
            if (state.ready >= 3) throw new DOMException('Response in progress', 'InvalidStateError');
            const type = String(value);
            if (!['', 'text', 'json', 'blob', 'arraybuffer'].includes(type))
                throw new DOMException('Unsupported response type', 'NotSupportedError');
            state.type = type;
        }

        get responseText() {
            const state = xhrState.get(this);
            if (state.type && state.type !== 'text')
                throw new DOMException('Expected a text response', 'InvalidStateError');
            return state.ready >= 3 ? (state.body ?? '') : '';
        }

        get response() {
            const state = xhrState.get(this);
            if (!state.type || state.type === 'text') return this.responseText;
            return state.ready === 4 ? (state.body ?? null) : null;
        }

        get responseXML() {
            return null;
        }

        get withCredentials() {
            return false;
        }

        set withCredentials(value) {
            if (value) throw new DOMException('Credentials disabled', 'SecurityError');
        }

        get timeout() {
            return xhrState.get(this).timeout;
        }

        set timeout(value) {
            const state = xhrState.get(this);
            state.timeout = Math.trunc(clamp(value, 0, 3600000));
            xhrDeadline(this, state);
        }

        open(method, input, async = true, user = null, password = null) {
            if (arguments.length < 2) throw new TypeError('Expected method and URL');
            if (!async) throw new DOMException('Synchronous request disabled', 'InvalidAccessError');
            if (String(method).toUpperCase() !== 'GET' || user != null || password != null)
                throw new DOMException('Only uncredentialed GET is supported', 'SecurityError');
            const url = new URL(input, page.location.href);
            if (page.local || url.protocol !== 'https:' || url.origin !== page.location.origin)
                throw new DOMException('Expected a same-origin HTTPS address', 'SecurityError');
            const previous = xhrState.get(this);
            xhrCancel(previous);
            const state = { type: previous.type, timeout: previous.timeout, url: url.href, ready: 1 };
            xhrState.set(this, state);
            if (previous.ready !== 1) xhrReady(this, state, 1);
        }

        setRequestHeader() {
            const state = xhrState.get(this);
            if (state.ready !== 1 || state.controller)
                throw new DOMException('Request is not open', 'InvalidStateError');
            throw new DOMException('Custom request headers disabled', 'SecurityError');
        }

        getResponseHeader(name) {
            return xhrState.get(this).reply?.headers.get(name) ?? null;
        }

        getAllResponseHeaders() {
            const reply = xhrState.get(this).reply;
            let fields = '';
            if (reply)
                for (const [name, value] of reply.headers) fields += name + ': ' + value + '\r\n';
            return fields;
        }

        send(body = null) {
            const state = xhrState.get(this);
            if (state.ready !== 1 || state.controller)
                throw new DOMException('Request is not open', 'InvalidStateError');
            if (body != null) throw new DOMException('Request bodies disabled', 'SecurityError');
            state.controller = new AbortController();
            state.started = now();
            xhrProgress(this, 'loadstart');
            if (state !== xhrState.get(this) || !state.controller) return;
            xhrDeadline(this, state);
            if (!state.controller) return;
            fetchResource(state.url, {
                mode: 'same-origin',
                credentials: 'omit',
                signal: state.controller.signal,
            })
                .then(reply => xhrReceive(this, state, reply))
                .catch(() => xhrError(this, state, 'error'));
        }

        abort() {
            const state = xhrState.get(this);
            xhrError(this, state, 'abort');
            if (state === xhrState.get(this) && state.ready === 4) {
                state.ready = 0;
                state.reply = null;
                state.body = null;
            }
        }
    }

    for (const [index, name] of ['UNSENT', 'OPENED', 'HEADERS_RECEIVED', 'LOADING', 'DONE'].entries()) {
        const descriptor = { value: index, enumerable: true };
        Object.defineProperty(XMLHttpRequest, name, descriptor);
        Object.defineProperty(XMLHttpRequest.prototype, name, descriptor);
    }
