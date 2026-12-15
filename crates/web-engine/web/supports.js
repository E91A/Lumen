    function feature(property, value) {
        const name = String(property).trim().toLowerCase();
        const v = String(value).trim().toLowerCase();
        if (!v || v.length > 1024 || /[{};]/.test(v)) return false;
        if (/^--[\w-]+$/.test(name)) return true;
        switch (name) {
            case 'display':
                return /^(none|block|inline|inline-block|contents|table-cell|table-row|(?:inline-)?(?:grid|flex|table))$/.test(
                    v
                );
            case 'z-index':
                return v === 'auto' || /^[+-]?\d+$/.test(v);
            case 'position':
                return /^(static|absolute|relative|fixed)$/.test(v);
            case 'box-sizing':
                return /^(content-box|border-box)$/.test(v);
            case 'color':
            case 'background-color':
            case 'border-color':
                return color(v, -1, 0) !== -1;
            case 'background-image':
                return v === 'none' || !!gradientLayer(v, { ink: 0xff20242a, font: 16 });
            case 'mask-image':
            case '-webkit-mask-image':
                return v === 'none' || /^url\(\s*['"]?data:image\//.test(v);
            case 'aspect-ratio':
                return /^\d+(?:\.\d+)?(?:\s*\/\s*\d+(?:\.\d+)?)?$/.test(v);
            case 'grid-template-areas':
                return v === 'none' || !!areaTemplate(v);
            case 'grid-auto-flow':
                return gridFlow.test(v);
            case 'grid-auto-columns':
            case 'grid-auto-rows':
                return v === 'auto' || /^minmax\(.+\)$|^\d+(?:\.\d+)?(?:px|fr|%)$/.test(v);
            case 'grid-template-columns':
            case 'grid-template-rows':
                return /(?:minmax|repeat)\(|^\d+(?:\.\d+)?(?:px|fr|%)/.test(v);
            case 'flex-direction':
                return /^(row|column)(-reverse)?$/.test(v);
            case 'flex-wrap':
                return /^(nowrap|wrap|wrap-reverse)$/.test(v);
            case 'flex':
                return /^(?:none|auto|\d+(?:\.\d+)?(?:\s+\d+)?(?:\s+[\w%]+)?)$/.test(v);
            case 'justify-content':
            case 'justify-items':
            case 'align-items':
            case 'align-self':
            case 'align-content':
            case 'place-items':
                return /^(start|center|end|stretch|flex-start|flex-end|space-(?:evenly|between|around))$/.test(
                    v
                );
            case 'text-align':
                return /^(left|center|right)$/.test(v);
            case 'white-space':
                return /^(normal|nowrap|pre|pre-wrap)$/.test(v);
            case 'font-weight':
                return /^(normal|bold|bolder|[1-9]00)$/.test(v);
        }
        if (
            /^(?:(?:min-|max-)?(?:width|height|inline-size|block-size)|top|left|right|bottom|border-radius|(?:column-|row-)?gap|font-size|line-height|(?:padding|margin)(?:-(?:top|right|bottom|left|inline|block))?)$/.test(
                name
            )
        ) {
            if (/^var\(--[\w-]+\)$/.test(v)) return true;
            return unit(v, 16) !== null && (!/^[\d.]+$/.test(v) || v === '0' || name === 'line-height');
        }
        return false;
    }

    function supported(source, depth = 0) {
        const s = source.trim();
        if (!s || s.length > 1024 || depth > 6) return false;
        const parts = splitOutside(s, /\s/);
        if (!parts.length) return false;
        if (parts[0] === 'not') return parts.length === 2 && !supported(parts[1], depth + 1);
        if (parts.length > 1) {
            const op = parts[1];
            if (
                (op !== 'or' && op !== 'and') ||
                !(parts.length % 2) ||
                parts.some((v, i) => i % 2 && v !== op)
            )
                return false;
            const operands = parts.filter((_, i) => !(i % 2));
            return op === 'and'
                ? operands.every(p => supported(p, depth + 1))
                : operands.some(p => supported(p, depth + 1));
        }
        if (/^selector\(.+\)$/.test(s)) return selectors(s.slice(9, -1)).length === 1;
        if (!s.startsWith('(') || !s.endsWith(')')) return false;
        const inner = s.slice(1, -1).trim();
        if (/^(?:\(|not\s|selector\()/.test(inner)) return supported(inner, depth + 1);
        const split = inner.indexOf(':');
        return split > 0 && feature(inner.slice(0, split), inner.slice(split + 1));
    }

    function supports(name, value) {
        if (arguments.length === 2) return feature(name, value);
        const input = String(name).trim();
        return supported(input) || (/^[\w-]+\s*:/.test(input) && supported('(' + input + ')'));
    }

    define('CSS', Object.freeze({ supports, escape: escapeIdentifier }));
