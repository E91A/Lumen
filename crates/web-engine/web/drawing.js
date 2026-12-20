    function canvasSize(canvas, name, fallback) {
        const value = canvas.getAttribute(name);
        if (!value || !/^\s*\+?\d+\s*$/.test(value)) return fallback;
        const n = Number(value);
        return n <= 0x7fffffff ? n : fallback;
    }

    const drawing = lazyFeature('drawing', () => ({
        DOMException,
        color,
        dirty,
        submit: port.canvas,
    }));
    exposeFeature(drawing, ['ImageData', 'CanvasRenderingContext2D']);

    function context2D(canvas, type, options) {
        if (String(type) !== '2d') return null;
        return drawing().context2D(canvas, options);
    }

    function resetCanvas(canvas) {
        drawing.current()?.resetCanvas(canvas);
    }

    function canvasPicture(canvas) {
        return drawing.current()?.canvasPicture(canvas) ?? null;
    }
