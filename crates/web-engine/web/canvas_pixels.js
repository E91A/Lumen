    const canvasPixels = 256 * 1024;
    const pagePixels = 384 * 1024;
    let activePixels = 0;
    let displayedCanvases = 0;
    const canvasContexts = new WeakMap();
    const drawingStates = new WeakMap();

    function pixelCount(width, height) {
        return width > 0 &&
            height > 0 &&
            width <= 2048 &&
            height <= 2048 &&
            width * height <= canvasPixels
            ? width * height
            : 0;
    }

    class ImageData {
        constructor(first, second, third) {
            const supplied = first instanceof Uint8ClampedArray;
            const width = Math.trunc(supplied ? second : first);
            const height =
                supplied && (third == null || typeof third === 'object')
                    ? first.length / (4 * width)
                    : Math.trunc(supplied ? third : second);
            const count = pixelCount(width, height);
            if (!count || !Number.isInteger(height) || (supplied && first.length !== 4 * count))
                throw new DOMException('Invalid image dimensions', 'IndexSizeError');
            Object.defineProperties(this, {
                width: { value: width, enumerable: true },
                height: { value: height, enumerable: true },
                data: { value: supplied ? first : new Uint8ClampedArray(4 * count), enumerable: true },
                colorSpace: { value: 'srgb', enumerable: true },
            });
        }
    }

    function pixelStore(state) {
        if (state.pixels) return state.pixels;
        const count = pixelCount(state.width, state.height);
        if (!count || count > pagePixels - activePixels) return null;
        const data = new Uint8ClampedArray(4 * count);
        state.words = new Uint32Array(data.buffer);
        if (!state.alpha) state.words.fill(0xff000000);
        state.pixels = data;
        activePixels += count;
        return data;
    }

    function canvasChanged(state) {
        state.changed = true;
        if (state.canvas.isConnected) dirty();
    }

    function pixelBounds(x, y, w, h, width, height) {
        const left = Math.max(0, Math.round(Math.min(x, x + w)));
        const top = Math.max(0, Math.round(Math.min(y, y + h)));
        const right = Math.min(width, Math.round(Math.max(x, x + w)));
        const bottom = Math.min(height, Math.round(Math.max(y, y + h)));
        return left < right && top < bottom ? [left, top, right, bottom] : null;
    }

    function paintPixels(state, rect, ink) {
        const [left, top, right, bottom] = rect;
        const clear = ink === null;
        const a = clear ? 0 : Math.round((ink >>> 24) * state.paint.alpha);
        if (!clear && !a) return;
        const bytes = pixelStore(state);
        if (!bytes) return;
        const r = (ink >>> 16) & 255,
            g = (ink >>> 8) & 255,
            b = ink & 255;
        const word = clear ? (state.alpha ? 0 : 0xff000000) : 0xff000000 | (b << 16) | (g << 8) | r;
        for (let y = top; y < bottom; y++) {
            const row = y * state.width;
            if (clear || a === 255) {
                state.words.fill(word, row + left, row + right);
                continue;
            }
            for (let i = (row + left) * 4; i < (row + right) * 4; i += 4) {
                const old = bytes[i + 3] * (1 - a / 255);
                const total = a + old;
                bytes[i] = (r * a + bytes[i] * old) / total;
                bytes[i + 1] = (g * a + bytes[i + 1] * old) / total;
                bytes[i + 2] = (b * a + bytes[i + 2] * old) / total;
                bytes[i + 3] = total;
            }
        }
        canvasChanged(state);
    }

    function copyPixels(source, target, x, y, region) {
        const [sx, sy, ex, ey] = region;
        const left = Math.max(sx, -x),
            top = Math.max(sy, -y);
        const right = Math.min(ex, target.width - x),
            bottom = Math.min(ey, target.height - y);
        if (left >= right || top >= bottom) return false;
        for (let row = top; row < bottom; row++) {
            const start = (source.width * row + left) * 4;
            const offset = (target.width * (row + y) + left + x) * 4;
            const length = (right - left) * 4;
            target.data.set(source.data.subarray(start, start + length), offset);
            if (target.alpha === false)
                for (let i = offset + 3; i < offset + length; i += 4) target.data[i] = 255;
        }
        return true;
    }

    function canvasPicture(canvas) {
        const state = drawingStates.get(canvasContexts.get(canvas));
        if (!state) return null;
        if (!state.changed) return state.picture;
        if (!state.pixels && !state.alpha) pixelStore(state);
        if (!state.pixels) return null;
        if (!state.slot) {
            if (displayedCanvases >= 8) return null;
            state.slot = ++displayedCanvases;
        }
        const { slot, width, height, pixels } = state;
        const id = submit(slot, width, height, pixels.buffer);
        state.picture = id ? { id, width, height } : null;
        state.changed = false;
        return state.picture;
    }
