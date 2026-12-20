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

    const parsedVectors = new WeakSet();
    const vectorStructure = new Set(
        (
            'title desc use symbol clippath mask marker pattern tspan textpath radialgradient ' +
            'filter feblend fecolormatrix fecomponenttransfer fecomposite feconvolvematrix ' +
            'fediffuselighting fedisplacementmap fedistantlight fedropshadow feflood ' +
            'fefunca fefuncb fefuncg fefuncr fegaussianblur femerge femergenode ' +
            'femorphology feoffset fepointlight fespecularlighting fespotlight fetile feturbulence'
        ).split(' ')
    );

    function parseVectorTree(source, start, end, root, append, limit) {
        const stack = [root];
        let count = 0;
        parsedVectors.add(root);
        for (let i = start; i < end && count++ < 256 && lastId < idLimit(limit); ) {
            const parent = stack.at(-1);
            if (source[i] !== '<') {
                const next = source.indexOf('<', i);
                if (next < 0 || next >= end) break;
                append(parent, new Text(unescapeHTML(source.slice(i, next))));
                i = next;
                continue;
            }
            if (source.startsWith('<!--', i)) {
                const stop = source.indexOf('-->', i + 4);
                if (stop < 0 || stop >= end) break;
                if (stop - i <= 1028) append(parent, new Comment(source.slice(i + 4, stop)));
                i = stop + 3;
                continue;
            }
            const stop = tagEnd(source, i + 1);
            if (stop < 0 || stop >= end) break;
            const raw = source.slice(i + 1, stop).trim();
            i = stop + 1;
            const match = /^(\/?)([a-z][\w-]*)(?=[\s/]|$)/i.exec(raw);
            if (!match) continue;
            const name = match[2].toLowerCase();
            if (match[1]) {
                if (stack.length === 1 || parent.localName !== name) break;
                stack.pop();
                continue;
            }
            if (stack.length >= 16 || (!vectorTags.has(name) && !vectorStructure.has(name))) break;
            const element = makeVector(name);
            readAttributes(element, raw.slice(match[0].length));
            append(parent, element);
            if (!raw.endsWith('/')) stack.push(element);
        }
    }

    function invalidateVector(node) {
        let root = node;
        while (root.parentElement?._ns === svgNamespace) root = root.parentElement;
        if (root.localName === 'svg') {
            parsedVectors.delete(root);
            vectorSources.delete(root);
            if (!root.firstElementChild) pictureNodes.delete(root);
        }
    }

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
