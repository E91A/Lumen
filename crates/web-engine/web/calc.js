    function expression(input, font, base) {
        if (input.length > 512) return null;
        const tokens = input.match(/(?:\d+(?:\.\d*)?|\.\d+)(?:[a-z]+|%)?|[a-z]+|[^\s]/g);
        if (!tokens || tokens.length > 96) return null;
        let pos = 0;

        function factor(depth) {
            if (depth > 8 || pos >= tokens.length) return null;
            const sign = tokens[pos] === '-' ? (pos++, -1) : tokens[pos] === '+' ? (pos++, 1) : 1;
            const token = tokens[pos++];
            if (!token) return null;
            if (/^[\d.]/.test(token)) {
                if (/^[\d.]+$/.test(token)) return { n: sign * Number(token), length: false };
                const v = unit(token, font, base);
                return v === null ? null : { n: sign * v, length: true };
            }
            if (
                token !== '(' &&
                (!['calc', 'min', 'max', 'clamp'].includes(token) || tokens[pos++] !== '(')
            )
                return null;
            const args = [];
            do {
                const v = sum(depth + 1);
                if (!v || args.length >= 16 || (args[0] && args[0].length !== v.length)) return null;
                args.push(v);
                if (tokens[pos] !== ',') break;
                pos++;
            } while (pos < tokens.length);
            if (tokens[pos++] !== ')') return null;
            const values = args.map(a => a.n);
            let n;
            if (token === 'clamp' && values.length === 3)
                n = Math.max(values[0], Math.min(values[1], values[2]));
            else if (token === 'min') n = Math.min(...values);
            else if (token === 'max') n = Math.max(...values);
            else if ((token === '(' || token === 'calc') && values.length === 1) n = values[0];
            else return null;
            return { n: sign * n, length: args[0].length };
        }

        function product(depth) {
            const a = factor(depth);
            if (!a) return null;
            while (tokens[pos] === '*' || tokens[pos] === '/') {
                const divide = tokens[pos++] === '/';
                const b = factor(depth);
                if (!b || (divide ? b.length || !b.n : a.length && b.length)) return null;
                a.n = divide ? a.n / b.n : a.n * b.n;
                a.length ||= b.length;
            }
            return a;
        }

        function sum(depth) {
            const a = product(depth);
            if (!a) return null;
            while (tokens[pos] === '+' || tokens[pos] === '-') {
                const sub = tokens[pos++] === '-';
                const b = product(depth);
                if (!b || a.length !== b.length) return null;
                a.n += sub ? -b.n : b.n;
            }
            return a;
        }

        const result = factor(0);
        return result && pos === tokens.length && Number.isFinite(result.n)
            ? clamp(result.n, -8192, 8192)
            : null;
    }
