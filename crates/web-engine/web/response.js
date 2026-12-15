    const responseBodies = new WeakMap();
    const objectURLs = new Map();
    let objectBytes = 0,
        objectId = 0;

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
            responseBodies.set(this, { value, used: false });
            const status = Number(init?.status ?? 200);
            if (!Number.isInteger(status) || status < 200 || status > 599)
                throw new RangeError('Invalid response status');
            this.status = status;
            this.statusText = String(init?.statusText ?? '');
            this.url = '';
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
            return copy;
        }

        async text() {
            const body = useBody(this);
            return blobData.has(body) ? body.text() : body;
        }

        async blob() {
            const body = useBody(this);
            return blobData.has(body) ? body : new Blob([body], { type: 'text/plain;charset=utf-8' });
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

    function imageType(type) {
        return (
            type === 'image/png' ||
            type === 'image/jpeg' ||
            type === 'image/webp' ||
            type === 'image/gif' ||
            type === 'image/svg+xml'
        );
    }

    function binaryBody(bytes, type, request) {
        if (
            !imageType(type) ||
            !(bytes instanceof ArrayBuffer) ||
            bytes.byteLength > 120 * 1024 ||
            !bytes.byteLength ||
            !['IMAGE', 'FETCH'].includes(request.kind)
        )
            throw new TypeError('Invalid image response');
        if (request.integrity && !port.integrity(bytes, request.integrity, true))
            throw new TypeError('The resource failed its integrity check');
        if (request.kind === 'IMAGE') return bytes;
        const blob = Object.create(Blob.prototype);
        blobData.set(blob, { bytes: new Uint8Array(bytes), type });
        return blob;
    }

    function objectImage(url) {
        if (page.protected || !page.images) return;
        const record = objectURLs.get(url);
        if (!record || !imageType(record.type) || record.bytes.byteLength > 120 * 1024) return;
        return record.bytes;
    }

    URL.createObjectURL = function (value) {
        const data = blobData.get(value);
        if (!data) throw new TypeError('Expected a Blob');
        const size = data.bytes.byteLength;
        if (objectURLs.size >= 32 || size > 512 * 1024 - objectBytes)
            throw new DOMException('Object URL limit reached', 'QuotaExceededError');
        const url =
            'blob:' +
            page.location.origin +
            '/' +
            (++objectId).toString(16).padStart(8, '0') +
            '-0000-4000-8000-' +
            Math.floor(Math.random() * 2 ** 48)
                .toString(16)
                .padStart(12, '0');
        objectURLs.set(url, { bytes: data.bytes.slice(), type: data.type });
        objectBytes += size;
        return url;
    };

    URL.revokeObjectURL = function (value) {
        const url = String(value);
        const data = objectURLs.get(url);
        if (!data) return;
        objectBytes -= data.bytes.byteLength;
        objectURLs.delete(url);
        pictureCache.delete(url);
    };

    define('Response', Response);
    define('fetch', async (url, options = {}) => {
        if (
            String(options.method || 'GET').toUpperCase() !== 'GET' ||
            options.body != null ||
            options.credentials === 'include' ||
            options.headers != null
        )
            throw new TypeError('Only uncredentialed GET is supported');
        const address = String(url).trim();
        if (/^blob:/i.test(address)) {
            const record = objectURLs.get(address);
            if (!record || page.protected || !page.scripts || options.integrity)
                throw new TypeError('Unknown object URL');
            const response = new Response(new Blob([record.bytes], { type: record.type }));
            response.url = address;
            return response;
        }
        const body = await resource('FETCH', address, undefined, options.integrity ?? '');
        const response = new Response(body);
        response.url = resolve(address);
        return response;
    });
