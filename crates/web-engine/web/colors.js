    const named = {
        aliceblue: 0xf0f8ff,
        antiquewhite: 0xfaebd7,
        aqua: 0x00ffff,
        aquamarine: 0x7fffd4,
        azure: 0xf0ffff,
        beige: 0xf5f5dc,
        bisque: 0xffe4c4,
        black: 0x000000,
        blanchedalmond: 0xffebcd,
        blue: 0x0000ff,
        blueviolet: 0x8a2be2,
        brown: 0xa52a2a,
        burlywood: 0xdeb887,
        cadetblue: 0x5f9ea0,
        chartreuse: 0x7fff00,
        chocolate: 0xd2691e,
        coral: 0xff7f50,
        cornflowerblue: 0x6495ed,
        cornsilk: 0xfff8dc,
        crimson: 0xdc143c,
        cyan: 0x00ffff,
        darkblue: 0x00008b,
        darkcyan: 0x008b8b,
        darkgoldenrod: 0xb8860b,
        darkgray: 0xa9a9a9,
        darkgrey: 0xa9a9a9,
        darkgreen: 0x006400,
        darkkhaki: 0xbdb76b,
        darkmagenta: 0x8b008b,
        darkolivegreen: 0x556b2f,
        darkorange: 0xff8c00,
        darkorchid: 0x9932cc,
        darkred: 0x8b0000,
        darksalmon: 0xe9967a,
        darkseagreen: 0x8fbc8f,
        darkslateblue: 0x483d8b,
        darkslategray: 0x2f4f4f,
        darkslategrey: 0x2f4f4f,
        darkturquoise: 0x00ced1,
        darkviolet: 0x9400d3,
        deeppink: 0xff1493,
        deepskyblue: 0x00bfff,
        dimgray: 0x696969,
        dimgrey: 0x696969,
        dodgerblue: 0x1e90ff,
        firebrick: 0xb22222,
        floralwhite: 0xfffaf0,
        forestgreen: 0x228b22,
        fuchsia: 0xff00ff,
        gainsboro: 0xdcdcdc,
        ghostwhite: 0xf8f8ff,
        gold: 0xffd700,
        goldenrod: 0xdaa520,
        gray: 0x808080,
        grey: 0x808080,
        green: 0x008000,
        greenyellow: 0xadff2f,
        honeydew: 0xf0fff0,
        hotpink: 0xff69b4,
        indianred: 0xcd5c5c,
        indigo: 0x4b0082,
        ivory: 0xfffff0,
        khaki: 0xf0e68c,
        lavender: 0xe6e6fa,
        lavenderblush: 0xfff0f5,
        lawngreen: 0x7cfc00,
        lemonchiffon: 0xfffacd,
        lightblue: 0xadd8e6,
        lightcoral: 0xf08080,
        lightcyan: 0xe0ffff,
        lightgoldenrodyellow: 0xfafad2,
        lightgreen: 0x90ee90,
        lightgray: 0xd3d3d3,
        lightgrey: 0xd3d3d3,
        lightpink: 0xffb6c1,
        lightsalmon: 0xffa07a,
        lightseagreen: 0x20b2aa,
        lightskyblue: 0x87cefa,
        lightslategray: 0x778899,
        lightslategrey: 0x778899,
        lightsteelblue: 0xb0c4de,
        lightyellow: 0xffffe0,
        lime: 0x00ff00,
        limegreen: 0x32cd32,
        linen: 0xfaf0e6,
        magenta: 0xff00ff,
        maroon: 0x800000,
        mediumaquamarine: 0x66cdaa,
        mediumblue: 0x0000cd,
        mediumorchid: 0xba55d3,
        mediumpurple: 0x9370db,
        mediumseagreen: 0x3cb371,
        mediumslateblue: 0x7b68ee,
        mediumspringgreen: 0x00fa9a,
        mediumturquoise: 0x48d1cc,
        mediumvioletred: 0xc71585,
        midnightblue: 0x191970,
        mintcream: 0xf5fffa,
        mistyrose: 0xffe4e1,
        moccasin: 0xffe4b5,
        navajowhite: 0xffdead,
        navy: 0x000080,
        oldlace: 0xfdf5e6,
        olive: 0x808000,
        olivedrab: 0x6b8e23,
        orange: 0xffa500,
        orangered: 0xff4500,
        orchid: 0xda70d6,
        palegoldenrod: 0xeee8aa,
        palegreen: 0x98fb98,
        paleturquoise: 0xafeeee,
        palevioletred: 0xdb7093,
        papayawhip: 0xffefd5,
        peachpuff: 0xffdab9,
        peru: 0xcd853f,
        pink: 0xffc0cb,
        plum: 0xdda0dd,
        powderblue: 0xb0e0e6,
        purple: 0x800080,
        rebeccapurple: 0x663399,
        red: 0xff0000,
        rosybrown: 0xbc8f8f,
        royalblue: 0x4169e1,
        saddlebrown: 0x8b4513,
        salmon: 0xfa8072,
        sandybrown: 0xf4a460,
        seagreen: 0x2e8b57,
        seashell: 0xfff5ee,
        sienna: 0xa0522d,
        silver: 0xc0c0c0,
        skyblue: 0x87ceeb,
        slateblue: 0x6a5acd,
        slategray: 0x708090,
        slategrey: 0x708090,
        snow: 0xfffafa,
        springgreen: 0x00ff7f,
        steelblue: 0x4682b4,
        tan: 0xd2b48c,
        teal: 0x008080,
        thistle: 0xd8bfd8,
        tomato: 0xff6347,
        turquoise: 0x40e0d0,
        violet: 0xee82ee,
        wheat: 0xf5deb3,
        white: 0xffffff,
        whitesmoke: 0xf5f5f5,
        yellow: 0xffff00,
        yellowgreen: 0x9acd32,
    };
    const rgba = (r, g, b, a = 1) =>
        ((Math.round(clamp(a, 0, 1) * 255) << 24) |
            (Math.round(clamp(r, 0, 255)) << 16) |
            (Math.round(clamp(g, 0, 255)) << 8) |
            Math.round(clamp(b, 0, 255))) >>>
        0;

    const parsedColors = new Map();

    function color(value, fallback = 0, current = null, depth = 0) {
        if (!value || typeof value !== 'string' || value.length > 2048) return fallback;
        const s = value.trim().toLowerCase();
        if (s === 'transparent') return 0;
        if (Object.hasOwn(named, s)) return (named[s] | 0xff000000) >>> 0;
        if (/^#[0-9a-f]{3,8}$/.test(s)) {
            let code = s.slice(1);
            if (code.length === 3 || code.length === 4) code = [...code].map(c => c + c).join('');
            if (code.length === 6) return (parseInt(code, 16) | 0xff000000) >>> 0;
            if (code.length === 8) return parseInt(code.slice(-2) + code.slice(0, 6), 16);
        }
        if (s === 'currentcolor') return current ?? fallback;
        if (!s.endsWith(')')) return fallback;
        const cacheable = depth === 0 && s.length <= 192 && !s.includes('currentcolor');
        if (cacheable) {
            const cached = parsedColors.get(s);
            if (cached !== undefined) return cached;
        }
        const match = /^(rgba?|hsla?|hwb|(?:ok)?l(?:ab|ch)|color|color-mix)\(([\s\S]+)\)$/.exec(s);
        if (!match) return fallback;
        let [, space, body] = match;
        if (space === 'rgba' || space === 'hsla') space = space.slice(0, 3);
        const result =
            space === 'color-mix'
                ? mixColors(body.trim(), current, depth)
                : functionalColor(space, body.trim());
        if (cacheable && result != null && parsedColors.size < 128) parsedColors.set(s, result);
        return result ?? fallback;
    }

    function component(value, base = 1) {
        if (value === 'none') return 0;
        if (/^[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?%?$/.test(value)) {
            const n = parseFloat(value);
            return value.endsWith('%') ? (n * base) / 100 : n;
        }
        if (/^(?:calc|min|max|clamp)\(/.test(value) && !/[\d.][a-z]/.test(value)) {
            return expression(value, 16, base) ?? NaN;
        }
        return NaN;
    }

    function hueDegrees(value) {
        if (value === 'none') return 0;
        const match = /^([-+]?(?:\d+(?:\.\d*)?|\.\d+))(deg|grad|rad|turn)?$/.exec(value);
        if (!match) return NaN;
        const degrees =
            Number(match[1]) * ({ grad: 0.9, rad: 180 / Math.PI, turn: 360 }[match[2]] ?? 1);
        return ((degrees % 360) + 360) % 360;
    }

    function cylindrical(space, hue, first, second, alpha) {
        const a = clamp(first, 0, 1),
            b = clamp(second, 0, 1);
        if (space === 'hwb' && a + b >= 1) {
            const value = (255 * a) / (a + b);
            return rgba(value, value, value, alpha);
        }
        const center = space === 'hwb' ? 0.5 : b;
        const scale = space === 'hwb' ? 0.5 : a * Math.min(b, 1 - b);
        const channel = offset => {
            const k = (offset + hue / 30) % 12;
            const v = center - scale * Math.max(-1, Math.min(k - 3, 9 - k, 1));
            return 255 * (space === 'hwb' ? v * (1 - a - b) + a : v);
        };
        return rgba(channel(0), channel(8), channel(4), alpha);
    }

    function linearChannel(value) {
        const c = clamp(value, 0, 1);
        return 255 * (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);
    }

    function linearRGB(r, g, b, alpha) {
        return rgba(linearChannel(r), linearChannel(g), linearChannel(b), alpha);
    }

    function fromLMS(l, m, s, alpha) {
        const red = l ** 3,
            green = m ** 3,
            blue = s ** 3;
        return linearRGB(
            4.0767416621 * red - 3.3077115913 * green + 0.2309699292 * blue,
            -1.2684380046 * red + 2.6097574011 * green - 0.3413193965 * blue,
            -0.0041960863 * red - 0.7034186147 * green + 1.707614701 * blue,
            alpha
        );
    }

    function oklab(light, a, b, alpha) {
        const l = clamp(light, 0, 1);
        return fromLMS(
            l + 0.3963377774 * a + 0.2158037573 * b,
            l - 0.1055613458 * a - 0.0638541728 * b,
            l - 0.0894841775 * a - 1.291485548 * b,
            alpha
        );
    }

    const labAxis = n => (n > (6 / 29) ** 3 ? Math.cbrt(n) : n * (841 / 108) + 4 / 29);
    const xyzAxis = n => (n > 6 / 29 ? n ** 3 : (n - 4 / 29) * (108 / 841));

    function fromLabAxes(fx, fy, fz, alpha) {
        const x = xyzAxis(fx),
            y = xyzAxis(fy),
            z = xyzAxis(fz);
        return linearRGB(
            3.0222336522 * x - 1.617385998 * y - 0.4048476542 * z,
            -0.9438482461 * x + 1.9162543774 * y + 0.0275938687 * z,
            0.0693862739 * x - 0.2289767598 * y + 1.1595904859 * z,
            alpha
        );
    }

    function linearize(byte) {
        const c = byte / 255;
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    }

    function interpolationAxes(space, ink) {
        const r = linearize((ink >>> 16) & 255),
            g = linearize((ink >>> 8) & 255),
            b = linearize(ink & 255);
        if (space === 'srgb-linear') return [r, g, b];
        if (space === 'lab')
            return [
                labAxis(0.4522116582 * r + 0.3994122539 * g + 0.1483760878 * b),
                labAxis(0.2224931771 * r + 0.7168870131 * g + 0.0606198098 * b),
                labAxis(0.0168753409 * r + 0.1176594143 * g + 0.8654652448 * b),
            ];
        return [
            Math.cbrt(0.4122214695 * r + 0.5363325372 * g + 0.0514459933 * b),
            Math.cbrt(0.2119034958 * r + 0.6806995506 * g + 0.1073969535 * b),
            Math.cbrt(0.0883024592 * r + 0.2817188391 * g + 0.6299787017 * b),
        ];
    }

    function interpolate(space, left, right, t, alpha) {
        const a = interpolationAxes(space, left);
        const b = interpolationAxes(space, right);
        const mix = i => a[i] + (b[i] - a[i]) * t;
        const convert = space === 'lab' ? fromLabAxes : space === 'oklab' ? fromLMS : linearRGB;
        return convert(mix(0), mix(1), mix(2), alpha);
    }

    function polarColor(space, x, y, z, alpha) {
        const ok = space.startsWith('ok');
        const polar = space.endsWith('ch');
        const light = component(x, ok ? 1 : 100);
        let a = component(y, ok ? 0.4 : polar ? 150 : 125),
            b;
        if (polar) {
            const angle = (hueDegrees(z) * Math.PI) / 180;
            const chroma = Math.max(0, a);
            a = chroma * Math.cos(angle);
            b = chroma * Math.sin(angle);
        } else b = component(z, ok ? 0.4 : 125);
        const limit = ok ? 10 : 2048;
        if (![light, a, b].every(Number.isFinite) || Math.abs(a) > limit || Math.abs(b) > limit)
            return null;
        if (ok) return oklab(light, a, b, alpha);
        const fy = (clamp(light, 0, 100) + 16) / 116;
        return fromLabAxes(fy + a / 500, fy, fy - b / 200, alpha);
    }

    function colorChannels(space, text) {
        const comma = splitOutside(text, ',');
        if (comma.length === 1) {
            const [channels, alpha, extra] = splitOutside(text, '/');
            if (!channels || extra || text.endsWith('/') || text.startsWith('/')) return null;
            const values = splitOutside(channels, /\s/);
            if (values.length !== 3) return null;
            return [...values, alpha ?? '1'];
        }
        if (
            !['rgb', 'hsl'].includes(space) ||
            text.startsWith(',') ||
            text.endsWith(',') ||
            /,\s*,/.test(text)
        )
            return null;
        if (comma.length === 3) comma.push('1');
        return comma.length === 4 ? comma : null;
    }

    function functionalColor(space, text) {
        if (space === 'color') {
            const rgb = /^(srgb|srgb-linear)\s+([\s\S]+)$/.exec(text);
            if (!rgb) return null;
            space = rgb[1];
            text = rgb[2];
        }
        const values = colorChannels(space, text);
        if (!values) return null;
        const alpha = component(values[3]);
        if (!Number.isFinite(alpha)) return null;
        const [x, y, z] = values;
        if (space === 'hsl' || space === 'hwb') {
            const channels = [hueDegrees(x), component(y), component(z)];
            return channels.every(Number.isFinite) ? cylindrical(space, ...channels, alpha) : null;
        }
        if (/^(?:ok)?l(?:ab|ch)$/.test(space)) return polarColor(space, x, y, z, alpha);
        const channels = [x, y, z].map(v => component(v, space === 'rgb' ? 255 : 1));
        if (!channels.every(Number.isFinite)) return null;
        if (space === 'rgb') return rgba(...channels, alpha);
        return rgba(...channels.map(space === 'srgb' ? v => v * 255 : linearChannel), alpha);
    }

    function mixColors(text, current, depth) {
        if (depth >= 4) return null;
        const parts = splitOutside(text, ',');
        const space = /^in\s+(srgb(?:-linear)?|lab|oklab)$/.exec(parts[0])?.[1];
        if (parts.length !== 3 || !space || text.endsWith(',')) return null;
        const side = s => {
            const words = splitOutside(s, /\s/);
            if (words.length === 2 && words[0].endsWith('%')) words.reverse();
            if (words.length < 1 || words.length > 2) return null;
            let weight = null;
            if (words.length === 2) {
                weight = component(words[1]);
                if (!words[1].endsWith('%') || !(weight >= 0 && weight <= 1)) return null;
            }
            const ink = color(words[0], null, current, depth + 1);
            return ink === null ? null : { ink, weight };
        };
        const a = side(parts[1]),
            b = side(parts[2]);
        if (!a || !b) return null;
        const left = a.weight ?? 1 - (b.weight ?? 0.5);
        const right = b.weight ?? 1 - left;
        const sum = left + right;
        if (!sum) return null;
        const p = (a.ink >>> 24) * left,
            q = (b.ink >>> 24) * right;
        if (!p && !q) return 0;
        const alpha = (p + q) / (255 * Math.max(1, sum));
        if (!p || !q || a.ink === b.ink) {
            const ink = p ? a.ink : b.ink;
            return ((Math.round(alpha * 255) << 24) | (ink & 0xffffff)) >>> 0;
        }
        if (space !== 'srgb') return interpolate(space, a.ink, b.ink, q / (p + q), alpha);
        const channel = k => (((a.ink >>> k) & 255) * p + ((b.ink >>> k) & 255) * q) / (p + q);
        return rgba(channel(16), channel(8), channel(0), alpha);
    }
