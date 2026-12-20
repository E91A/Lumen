    function resetCanvas(canvas) {
        const state = drawingStates.get(canvasContexts.get(canvas));
        if (!state) return;
        if (state.pixels) activePixels -= state.pixels.length / 4;
        state.width = canvas.width;
        state.height = canvas.height;
        state.pixels = state.words = state.picture = null;
        state.paint = { fill: 0xff000000, stroke: 0xff000000, alpha: 1, lineWidth: 1 };
        state.saved = [];
        canvasChanged(state);
    }

    function canvasColor(ink) {
        const opacity = ink >>> 24;
        if (opacity === 255) return '#' + (ink & 0xffffff).toString(16).padStart(6, '0');
        return (
            'rgba(' +
            [
                (ink >>> 16) & 255,
                (ink >>> 8) & 255,
                ink & 255,
                Math.round((opacity * 1000) / 255) / 1000,
            ].join(', ') +
            ')'
        );
    }

    function context2D(canvas, options) {
        let context = canvasContexts.get(canvas);
        if (context) return context;
        const alpha = options?.alpha !== false;
        context = Object.create(CanvasRenderingContext2D.prototype);
        canvasContexts.set(canvas, context);
        drawingStates.set(context, { canvas, alpha });
        resetCanvas(canvas);
        return context;
    }

    class CanvasRenderingContext2D {
        constructor() {
            throw new TypeError('Use getContext to create a drawing context');
        }

        get canvas() {
            return drawingStates.get(this).canvas;
        }

        getContextAttributes() {
            return { alpha: drawingStates.get(this).alpha, colorSpace: 'srgb' };
        }

        save() {
            const state = drawingStates.get(this);
            if (state.saved.length < 32) state.saved.push({ ...state.paint });
        }

        restore() {
            const state = drawingStates.get(this);
            if (state.saved.length) state.paint = state.saved.pop();
        }

        reset() {
            resetCanvas(this.canvas);
        }

        get globalAlpha() {
            return drawingStates.get(this).paint.alpha;
        }

        set globalAlpha(value) {
            const n = Number(value);
            if (n >= 0 && n <= 1) drawingStates.get(this).paint.alpha = n;
        }

        get fillStyle() {
            return canvasColor(drawingStates.get(this).paint.fill);
        }

        set fillStyle(value) {
            const paint = drawingStates.get(this).paint;
            paint.fill = color(String(value), paint.fill, 0xff000000);
        }

        get strokeStyle() {
            return canvasColor(drawingStates.get(this).paint.stroke);
        }

        set strokeStyle(value) {
            const paint = drawingStates.get(this).paint;
            paint.stroke = color(String(value), paint.stroke, 0xff000000);
        }

        get lineWidth() {
            return drawingStates.get(this).paint.lineWidth;
        }

        set lineWidth(value) {
            const n = Number(value);
            if (Number.isFinite(n) && n > 0) drawingStates.get(this).paint.lineWidth = n;
        }

        fillRect(x, y, w, h) {
            const state = drawingStates.get(this);
            const rect = pixelBounds(+x, +y, +w, +h, state.width, state.height);
            if (rect) paintPixels(state, rect, state.paint.fill);
        }

        clearRect(x, y, w, h) {
            const state = drawingStates.get(this);
            const rect = pixelBounds(+x, +y, +w, +h, state.width, state.height);
            if (rect) paintPixels(state, rect, null);
        }

        createImageData(w, h) {
            if (w instanceof ImageData) return new ImageData(w.width, w.height);
            return new ImageData(Math.abs(w), Math.abs(h));
        }

        getImageData(x, y, w, h) {
            const state = drawingStates.get(this);
            x = Math.trunc(x);
            y = Math.trunc(y);
            w = Math.trunc(w);
            h = Math.trunc(h);
            const image = new ImageData(Math.abs(w), Math.abs(h));
            const left = w < 0 ? x + w : x,
                top = h < 0 ? y + h : y;
            const { width, height } = state;
            const data = state.pixels || (!state.alpha && pixelStore(state));
            if (data && Number.isFinite(left) && Number.isFinite(top))
                copyPixels({ data, width, height }, image, -left, -top, [0, 0, width, height]);
            return image;
        }

        putImageData(image, x, y, sx = 0, sy = 0, sw = image.width, sh = image.height) {
            if (!(image instanceof ImageData)) throw new TypeError('Expected ImageData');
            const state = drawingStates.get(this);
            x = Math.trunc(x);
            y = Math.trunc(y);
            if (!Number.isFinite(x) || !Number.isFinite(y)) return;
            const region = pixelBounds(+sx, +sy, +sw, +sh, image.width, image.height);
            if (!region) return;
            const data = pixelStore(state);
            const { width, height, alpha } = state;
            if (data && copyPixels(image, { data, width, height, alpha }, x, y, region))
                canvasChanged(state);
        }
    }
