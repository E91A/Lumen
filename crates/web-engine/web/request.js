    const requestRecords = new WeakMap();

    class Request {
        constructor(input, options = {}) {
            if (!arguments.length) throw new TypeError('Missing request URL');
            const prior = requestRecords.get(input);
            const url = prior?.url ?? new URL(input, page.location.href).href;
            const method = String(options?.method ?? prior?.method ?? 'GET').toUpperCase();
            const credentials = String(options?.credentials ?? prior?.credentials ?? 'same-origin');
            const mode = String(options?.mode ?? prior?.mode ?? 'cors');
            const cache = String(options?.cache ?? prior?.cache ?? 'default');
            if (!['default', 'no-cache', 'no-store', 'reload'].includes(cache))
                throw new TypeError('Unsupported cache mode');
            const integrity = String(options?.integrity ?? prior?.integrity ?? '');
            const signal = options?.signal === undefined ? prior?.signal : options.signal;
            if (
                method !== 'GET' ||
                options?.body != null ||
                !['omit', 'same-origin'].includes(credentials)
            )
                throw new TypeError('Only uncredentialed GET is supported');
            if (signal != null && !(signal instanceof AbortSignal))
                throw new TypeError('Expected an AbortSignal');
            if (!['cors', 'same-origin', 'no-cors'].includes(mode) || integrity.length > 4096)
                throw new TypeError('Invalid request options');
            const headers = new Headers(options?.headers ?? prior?.headers);
            requestRecords.set(this, {
                url,
                method,
                credentials,
                mode,
                integrity,
                cache,
                headers,
                signal: signal ?? new AbortSignal(),
            });
        }

        get url() {
            return requestRecords.get(this).url;
        }

        get method() {
            return requestRecords.get(this).method;
        }

        get headers() {
            return requestRecords.get(this).headers;
        }

        get signal() {
            return requestRecords.get(this).signal;
        }

        get mode() {
            return requestRecords.get(this).mode;
        }

        get credentials() {
            return requestRecords.get(this).credentials;
        }

        get integrity() {
            return requestRecords.get(this).integrity;
        }

        get cache() {
            return requestRecords.get(this).cache;
        }

        get body() {
            return null;
        }

        get bodyUsed() {
            return false;
        }

        clone() {
            return new Request(this);
        }
    }

    define('Request', Request);
