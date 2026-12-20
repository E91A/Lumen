    const objectURLs = new Map();
    const objectRecords = new WeakMap();
    const freshResponses = new WeakMap();
    const cachedImages = new Map();
    let objectBytes = 0,
        objectId = 0;

    function imageType(type) {
        return (
            type === 'image/png' ||
            type === 'image/jpeg' ||
            type === 'image/webp' ||
            type === 'image/gif' ||
            type === 'image/svg+xml'
        );
    }

    function responseBlob(data, timing) {
        const blob = Object.create(Blob.prototype);
        blobData.set(blob, data);
        if (timing) freshResponses.set(blob, timing);
        return blob;
    }

    function freshImage(url, cache, integrity) {
        const record = cachedImages.get(url);
        if (!record) return;
        if (cache !== 'default' || integrity || port.now() >= record.timing.until) {
            cachedImages.delete(url);
            return;
        }
        return responseBlob(record.data, record.timing);
    }

    function binaryBody(bytes, type, request, until, age) {
        const direct = ['IMAGE', 'XIMAGE', 'ICON', 'XTHUMB'].includes(request.kind);
        const raster = type === 'image/png' || type === 'image/jpeg' || type === 'image/webp';
        if (
            !imageType(type) ||
            (request.kind === 'XTHUMB' && (!raster || bytes.byteLength > 32 * 1024)) ||
            !(bytes instanceof ArrayBuffer) ||
            bytes.byteLength > (direct && raster ? 384 : 120) * 1024 ||
            !bytes.byteLength ||
            (!direct && request.kind !== 'FETCH')
        )
            throw new TypeError('Invalid image response');
        if (request.integrity && !port.integrity(bytes, request.integrity, true))
            throw new TypeError('The resource failed its integrity check');
        if (request.kind !== 'FETCH') return bytes;
        const batch = 1 + pendingResources.filter(r => r.kind === 'FETCH').length;
        page.imageBatch = Math.max(page.imageBatch || 1, Math.min(12, batch));
        const received = port.now();
        const allowed =
            Number.isSafeInteger(until) &&
            until > received &&
            until <= received + 30000 &&
            Number.isInteger(age) &&
            age >= 0 &&
            age <= 4294967295 &&
            request.cache !== 'no-store' &&
            !request.integrity;
        const timing = allowed ? { url: request.url, until, received, age } : null;
        return responseBlob({ content: new Uint8Array(bytes), type }, timing);
    }

    function objectImage(url) {
        if (page.protected || !page.images) return;
        const record = objectURLs.get(url);
        if (!record || !imageType(record.type) || record.content.length > 120 * 1024) return;
        return record;
    }

    function retainObject(data, timing) {
        let record = objectRecords.get(data);
        if (record?.refs) {
            ++record.refs;
            return record;
        }
        const size = data.content.length;
        const loan =
            page.imageBatch >= 8 && imageType(data.type) && size <= 120 * 1024
                ? port.imageRoom(page.imageBatch)
                : 0;
        if (size > LIMIT.objectBytes + loan - objectBytes)
            throw new DOMException('Object URL limit reached', 'QuotaExceededError');
        let content = data.content;
        if (typeof content !== 'string' && (content.byteOffset || size !== content.buffer.byteLength))
            content = content.slice();
        record = { content, type: data.type, refs: 1, timing };
        if (timing && timing.until > port.now()) {
            record.data = data;
            cachedImages.set(timing.url, record);
        }
        objectRecords.set(data, record);
        objectBytes += size;
        return record;
    }

    URL.createObjectURL = function (value) {
        const data = blobData.get(value);
        if (!data) throw new TypeError('Expected a Blob');
        if (objectURLs.size >= 32)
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
        objectURLs.set(url, retainObject(data, freshResponses.get(value)));
        return url;
    };

    URL.revokeObjectURL = function (value) {
        const url = String(value);
        const record = objectURLs.get(url);
        if (!record) return;
        objectURLs.delete(url);
        if (--record.refs) return;
        objectBytes -= record.content.length;
        if (!objectBytes && page.imageBatch >= 8) port.imageRoom(0);
        if (record.data && cachedImages.get(record.timing.url) === record)
            cachedImages.delete(record.timing.url);
    };
