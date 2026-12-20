    function invalidTransform() {
        throw new DOMException('Invalid transform', 'SyntaxError');
    }

    function transformTerm(name, args, metrics) {
        const numbers = [];
        const axis = name.at(-1);
        const count = args.length;
        const translation = name.startsWith('translate');
        const scaling = name.startsWith('scale');
        const angle = name.startsWith('rotate') || name.startsWith('skew');
        for (let i = 0; i < count; i++) {
            const token = args[i].trim();
            const match = /^([+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)([a-z]+|%)?$/.exec(token);
            if (!match) invalidTransform();
            let value = Number(match[1]);
            const suffix = match[2];
            if (translation || name === 'perspective') {
                const z = i === 2 || axis === 'z' || !translation;
                const base = !z && metrics ? metrics[i === 1 || axis === 'y' ? 3 : 2] : null;
                if (!suffix && value) invalidTransform();
                if (suffix === '%' && base == null) invalidTransform();
                if (!metrics && suffix && !/^(?:px|pt|pc|cm|mm|in|q)$/.test(suffix)) invalidTransform();
                value = unit(token, metrics?.[0], base);
            } else if (angle && (name !== 'rotate3d' || i === 3)) {
                if (suffix === 'rad') value *= 180 / Math.PI;
                else if (suffix === 'turn') value *= 360;
                else if (suffix === 'grad') value *= 0.9;
                else if (suffix !== 'deg' && (suffix || value)) invalidTransform();
            } else if (scaling && suffix === '%') value /= 100;
            else if (suffix) invalidTransform();
            if (!Number.isFinite(value)) invalidTransform();
            numbers.push(value);
        }

        const [x, y, z, degrees] = numbers;
        if ((name === 'matrix' && count === 6) || (name === 'matrix3d' && count === 16))
            return matrixFromList(numbers);
        if (translation || scaling) {
            const build = translation ? matrixTranslation : matrixScale;
            const neutral = translation ? 0 : 1;
            const kind = name.slice(translation ? 9 : 5);
            if (!kind && count <= 2) return build(x, y ?? (translation ? 0 : x));
            if (kind === '3d' && count === 3) return build(x, y, z);
            if (count === 1) {
                if (kind === 'x') return build(x, neutral);
                if (kind === 'y') return build(neutral, x);
                if (kind === 'z') return build(neutral, neutral, x);
            }
        }
        if (name === 'skew' && count <= 2) return matrixSkew(x, y ?? 0);
        if (name === 'rotate3d' && count === 4) return matrixRotation(x, y, z, degrees);
        if (count === 1) {
            if (name === 'rotate' || name === 'rotatez') return matrixRotation(0, 0, 1, x);
            if (name === 'rotatex') return matrixRotation(1, 0, 0, x);
            if (name === 'rotatey') return matrixRotation(0, 1, 0, x);
            if (name === 'skewx') return matrixSkew(x, 0);
            if (name === 'skewy') return matrixSkew(0, x);
            if (name === 'perspective' && x >= 0) {
                const result = matrixIdentity();
                result.data[11] = -1 / Math.max(x, 1);
                return result;
            }
        }
        invalidTransform();
    }

    function parseTransform(list, metrics) {
        if (list.length > 2048) invalidTransform();
        const text = list.trim().toLowerCase();
        if (!list || text === 'none') return matrixIdentity();
        const pattern = /([a-z][a-z0-9]*)\(([^()]*)\)\s*/y;
        let result;
        let count = 0;
        do {
            const match = pattern.exec(text);
            if (!match || ++count > 32) invalidTransform();
            const name = match[1];
            const term = transformTerm(name, match[2].split(','), metrics);
            if (/3d$|z$|^rotate[xy]$|^perspective$/.test(name)) term.planar = false;
            result = result ? matrixProduct(result, term) : term;
        } while (pattern.lastIndex < text.length);
        return result;
    }

    function computedTransform(el, style) {
        const text = style.raw.transform;
        const bounds = text.includes('%') && boxMetrics(el);
        const metrics = [style.font, 0, bounds?.[2], bounds?.[3]];
        return attempt(() => matrixString(parseTransform(text, metrics))) ?? text;
    }
