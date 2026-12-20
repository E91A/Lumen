    const responseBodies = new WeakMap();

    function useBody(response) {
        const body = responseBodies.get(response);
        if (body.used) throw new TypeError('Body consumed');
        body.used = true;
        return body.value;
    }

    class Response {
        constructor(body = '', init = {}) {
            let value = body;
            if (ArrayBuffer.isView(value) || value instanceof ArrayBuffer) value = new Blob([value]);
            if (!blobData.has(value)) value = String(value ?? '');
            const headers = new Headers(init?.headers);
            const type = blobData.get(value)?.type ?? 'text/plain;charset=UTF-8';
            if (type && body != null && !headers.has('content-type')) headers.set('content-type', type);
            responseBodies.set(this, { value, headers, used: false });
            const status = Number(init?.status ?? 200);
            if (!Number.isInteger(status) || status < 200 || status > 599)
                throw new RangeError('Invalid response status');
            this.status = status;
            this.statusText = String(init?.statusText ?? '');
            this.url = '';
        }

        get headers() {
            return responseBodies.get(this).headers;
        }

        get ok() {
            return this.status >= 200 && this.status < 300;
        }

        get bodyUsed() {
            return responseBodies.get(this).used;
        }

        clone() {
            if (this.bodyUsed) throw new TypeError('Body consumed');
            const copy = new Response(responseBodies.get(this).value, this);
            copy.url = this.url;
            headerLists.get(copy.headers).locked = headerLists.get(this.headers).locked;
            return copy;
        }

        async text() {
            const body = useBody(this);
            return blobData.has(body) ? body.text() : body;
        }

        async blob() {
            const body = useBody(this);
            return blobData.has(body)
                ? body
                : new Blob([body], { type: this.headers.get('content-type') || '' });
        }

        async arrayBuffer() {
            return (await this.blob()).arrayBuffer();
        }

        async bytes() {
            return (await this.blob()).bytes();
        }

        async json() {
            return parseJSON(await this.text());
        }
    }

    const fetchResource = async function fetch(input, options) {
        if (!arguments.length) throw new TypeError('Missing request URL');
        const request = requestRecords.get(new Request(input, options));
        const { url, integrity, signal, headers, cache } = request;
        if (headerLists.get(headers).fields.size)
            throw new TypeError('Custom request headers are not supported');
        signal.throwIfAborted();
        let body;
        if (url.startsWith('blob:')) {
            const record = objectURLs.get(url);
            if (!record || page.protected || !page.scripts || integrity)
                throw new TypeError('Unknown object URL');
            body = responseBlob({ content: record.content, type: record.type });
        } else {
            body = await resource(
                'FETCH',
                url,
                undefined,
                integrity,
                signal,
                cache,
                request.mode === 'cors',
                request
            );
            signal.throwIfAborted();
        }
        const catalog = url.startsWith('https:') && new URL(url).origin !== page.location.origin;
        const response = new Response(body);
        if (catalog || request.json) response.headers.set('content-type', 'application/json');
        if (catalog) response.type = 'cors';
        const timing = freshResponses.get(body);
        if (timing)
            response.headers.set('age', timing.age + Math.floor((now() - timing.received) / 1000));
        headerLists.get(response.headers).locked = true;
        response.url = url.split('#')[0];
        return response;
    };
