    const noncopyable = new WeakSet();

    function cloneData(input, budget = 32768, blobs = true) {
        const seen = new Map();

        function charge(bytes) {
            budget -= bytes;
            if (budget < 0) throw new DOMException('The data is too large', 'QuotaExceededError');
        }

        function clone(value, depth) {
            charge(16);
            if (typeof value === 'string') charge(2 * value.length);
            if (typeof value === 'bigint') charge(value.toString(16).length);
            if (
                value == null ||
                ['boolean', 'string', 'number', 'bigint', 'undefined'].includes(typeof value)
            )
                return value;
            if (seen.has(value)) return seen.get(value);
            if (depth > 32 || seen.size >= 256)
                throw new DOMException('The data is too complex', 'QuotaExceededError');
            if (
                typeof value !== 'object' ||
                noncopyable.has(value) ||
                value instanceof Node ||
                value instanceof Promise ||
                value instanceof WeakMap ||
                value instanceof WeakSet
            )
                throw new DOMException('Unsupported value', 'DataCloneError');
            let out;
            if (blobData.has(value)) {
                if (!blobs) throw new DOMException('Unsupported blob', 'DataCloneError');
                const data = blobData.get(value);
                charge(data.content.length + 2 * data.type.length + 2 * (data.name?.length ?? 0));
                out = copyBlob(data);
            } else if (value instanceof Date) out = new Date(value.getTime());
            else if (value instanceof RegExp) {
                charge(2 * value.source.length);
                out = new RegExp(value.source, value.flags);
            } else if (value instanceof ArrayBuffer) {
                charge(value.byteLength);
                out = value.slice(0);
            } else if (ArrayBuffer.isView(value)) {
                const bytes = clone(value.buffer, depth + 1);
                out = new value.constructor(
                    bytes,
                    value.byteOffset,
                    value instanceof DataView ? value.byteLength : value.length
                );
            } else if (value instanceof Map) {
                out = new Map();
                seen.set(value, out);
                for (const [k, v] of value) out.set(clone(k, depth + 1), clone(v, depth + 1));
            } else if (value instanceof Set) {
                out = new Set();
                seen.set(value, out);
                for (const v of value) out.add(clone(v, depth + 1));
            } else {
                if (Array.isArray(value)) {
                    charge(4 * value.length);
                    out = new Array(value.length);
                } else out = {};
                seen.set(value, out);
                for (const key of Object.keys(value)) {
                    charge(24 + 2 * key.length);
                    Object.defineProperty(out, key, {
                        enumerable: true,
                        configurable: true,
                        writable: true,
                        value: clone(value[key], depth + 1),
                    });
                }
            }
            seen.set(value, out);
            return out;
        }

        return clone(input, 0);
    }

    define('structuredClone', (input, options) => {
        if (options?.transfer?.length) throw new DOMException('Transfer unavailable', 'DataCloneError');
        return cloneData(input);
    });
