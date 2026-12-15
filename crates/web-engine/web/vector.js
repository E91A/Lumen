    const vectorTags = new Map(
        [
            'svg',
            'defs',
            'g',
            'path',
            'circle',
            'line',
            'ellipse',
            'rect',
            'text',
            'polygon',
            'polyline',
            'linearGradient',
            'stop',
        ].map(name => [name.toLowerCase(), name])
    );
    const vectorAttributes = new Map(
        'id d x y dx dy x1 y1 x2 y2 width height cx cy rx ry r points viewBox preserveAspectRatio gradientUnits gradientTransform offset transform'
            .split(' ')
            .map(name => [name.toLowerCase(), name])
    );
    const vectorStyles =
        'color fill fill-opacity fill-rule stroke stroke-width stroke-linecap stroke-linejoin stroke-opacity opacity stop-color stop-opacity text-anchor font-size'.split(
            ' '
        );

    function vectorMarkup(root) {
        const parts = [];
        let remaining = 122880,
            count = 0;

        function push(text) {
            if (text.length > remaining) throw new RangeError('Vector image too large');
            remaining -= text.length;
            parts.push(text);
        }

        function attribute(name, value) {
            if (value?.length && value.length <= remaining)
                push(' ' + name + '="' + escapeHTML(value).replace(/"/g, '&quot;') + '"');
        }

        function visit(el, depth) {
            if (depth > 16 || ++count > 256) throw new RangeError('Vector image too complex');
            const name = vectorTags.get(el.localName);
            if (!name) return;
            const style = el._computed;
            if (style?.raw.display === 'none' || el.hidden) return;
            push('<' + name);
            let sized = false;
            if (el === root && el.hasAttribute('viewBox') && style) {
                const w = unit(style.raw.width, style.font);
                const h = unit(style.raw.height, style.font);
                if (
                    typeof w === 'number' &&
                    typeof h === 'number' &&
                    w > 0 &&
                    w <= 2048 &&
                    h > 0 &&
                    h <= 2048
                ) {
                    attribute('width', String(w));
                    attribute('height', String(h));
                    sized = true;
                }
            }
            for (const [key, value] of Object.entries(el._attributes)) {
                if (sized && (key === 'width' || key === 'height')) continue;
                const attr = vectorAttributes.get(key);
                if (attr) attribute(attr, value);
            }
            for (const key of vectorStyles) {
                if (key === 'color' && style) {
                    if (el === root || style.ink !== el.parentElement?._computed?.ink)
                        attribute('color', vectorInk(style.ink));
                    continue;
                }
                const value = style?.raw[key] ?? el.getAttribute(key);
                if (value) attribute(key, style ? resolveVars(value, style.vars) : value);
            }
            push('>');
            for (const child of el.childNodes) {
                if (child.nodeType === 1) visit(child, depth + 1);
                else if (name === 'text' && child.nodeType === 3) push(escapeHTML(child.data));
            }
            push('</' + name + '>');
        }

        visit(root, 0);
        return parts.join('');
    }
