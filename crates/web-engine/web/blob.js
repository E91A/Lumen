    const blobData = new WeakMap();

    function mimeType(type) {
        const name = String(type ?? '');
        return /^[\x20-\x7e]*$/.test(name) ? name.toLowerCase() : '';
    }

    function blobPart(part, native, remaining) {
        const data = blobData.get(part);
        if (data) return data.content;
        if (part instanceof ArrayBuffer) return new Uint8Array(part);
        if (ArrayBuffer.isView(part))
            return new Uint8Array(part.buffer, part.byteOffset, part.byteLength);
        let text = String(part);
        if (native) text = text.replace(/\r\n?/g, '\n');
        if (text.length >= 1024 && text.length <= LIMIT.objectBytes && !/[^\x00-\x7f]/.test(text))
            return text;
        if (text.length > remaining) throw new RangeError('Blob exceeds size limit');
        return new TextEncoder().encode(text);
    }

    function blobBytes(content) {
        return typeof content === 'string' ? new TextEncoder().encode(content) : content;
    }

    class Blob {
        constructor(parts = [], options = {}) {
            const endings = String(options?.endings ?? 'transparent');
            if (!['transparent', 'native'].includes(endings))
                throw new TypeError('Unknown line endings');
            if (parts === null || !['object', 'function'].includes(typeof parts))
                throw new TypeError('Expected an iterable');
            const chunks = [];
            let size = 0;
            for (const part of parts) {
                if (chunks.length >= 1024) throw new RangeError('Too many blob parts');
                const value = blobPart(part, endings === 'native', LIMIT.inline - size);
                const singleText = !chunks.length && typeof value === 'string';
                size += value.length;
                if (size > (singleText ? LIMIT.objectBytes : LIMIT.inline))
                    throw new RangeError('Blob exceeds size limit');
                chunks.push(
                    ArrayBuffer.isView(part) || part instanceof ArrayBuffer ? value.slice() : value
                );
            }
            let content = chunks[0];
            if (chunks.length !== 1) {
                content = new Uint8Array(size);
                let offset = 0;
                for (const chunk of chunks) {
                    content.set(blobBytes(chunk), offset);
                    offset += chunk.length;
                }
            }
            blobData.set(this, { content, type: mimeType(options?.type) });
        }

        get size() {
            return blobData.get(this).content.length;
        }

        get type() {
            return blobData.get(this).type;
        }

        get [Symbol.toStringTag]() {
            return 'Blob';
        }

        slice(start = 0, end = this.size, type = '') {
            const data = blobData.get(this);
            const result = Object.create(Blob.prototype);
            const content =
                typeof data.content === 'string'
                    ? data.content.slice(start, end)
                    : data.content.subarray(start, end);
            blobData.set(result, { content, type: mimeType(type) });
            return result;
        }

        async bytes() {
            const { content } = blobData.get(this);
            return typeof content === 'string' ? blobBytes(content) : content.slice();
        }

        async arrayBuffer() {
            const { content } = blobData.get(this);
            return (typeof content === 'string' ? blobBytes(content) : content.slice()).buffer;
        }

        async text() {
            const { content } = blobData.get(this);
            return typeof content === 'string' ? content : new TextDecoder().decode(content);
        }
    }

    class File extends Blob {
        constructor(parts, name, options = {}) {
            if (arguments.length < 2) throw new TypeError('Expected contents and a name');
            super(parts, options);
            const modified = Number(options?.lastModified ?? Date.now());
            const data = blobData.get(this);
            data.name = String(name);
            data.modified = Number.isFinite(modified) ? Math.trunc(modified) : 0;
        }

        get name() {
            return blobData.get(this).name;
        }

        get lastModified() {
            return blobData.get(this).modified;
        }

        get [Symbol.toStringTag]() {
            return 'File';
        }
    }

    function copyBlob(data) {
        const file = data.name !== undefined;
        const result = Object.create(file ? File.prototype : Blob.prototype);
        blobData.set(result, { ...data, content: data.content.slice() });
        return result;
    }

    define('Blob', Blob);
    define('File', File);
