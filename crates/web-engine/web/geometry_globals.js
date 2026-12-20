    const matrices = lazyFeature('matrices', () => ({ DOMException, unit, attempt, boxMetrics }));

    function computedTransform(el, style) {
        const text = style.raw.transform;
        if (!text || text === 'none') return 'none';
        return matrices().computedTransform(el, style);
    }

    function installGeometry() {
        let classes;
        exposeFeature(
            () => (classes ??= matrices().geometryInterfaces()),
            ['DOMPoint', 'DOMPointReadOnly', 'DOMMatrix', 'DOMMatrixReadOnly']
        );
    }
