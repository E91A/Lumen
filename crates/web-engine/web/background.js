    function background(value) {
        const images = [],
            positions = [],
            sizes = [],
            repeats = [];
        let ink = 'transparent';
        for (const layer of splitOutside(value, /,/).slice(0, 8)) {
            const parts = splitOutside(layer, /\//);
            let image = 'none',
                repeat = 'repeat';
            const position = [],
                size = [];
            for (let i = 0; i < parts.length && i < 2; i++) {
                for (const word of splitOutside(parts[i], /\s/)) {
                    if (/^(?:url|linear-gradient|radial-gradient)\(/i.test(word)) image = word;
                    else if (/^(repeat(-[xy])?|no-repeat)$/.test(word)) repeat = word;
                    else if (color(word, -1, 0) !== -1) ink = word;
                    else if (
                        /^(?:auto|cover|contain|top|left|bottom|right|center|[-.0-9]|calc\()/.test(word)
                    )
                        (i === 0 ? position : size).push(word);
                }
            }
            images.push(image);
            positions.push(position.join(' ') || '0% 0%');
            sizes.push(size.join(' ') || 'auto');
            repeats.push(repeat);
        }
        const props = [
            ['background-color', ink],
            ['background-image', images.join(',') || 'none'],
        ];
        if (images.some(v => v !== 'none'))
            props.push(
                ['background-position', positions.join(',')],
                ['background-size', sizes.join(',')],
                ['background-repeat', repeats.join(',')]
            );
        return props;
    }

    function backgroundSource(value, base) {
        const match = /^url\(\s*(?:"([^"]+)"|'([^']+)'|([^'"\s)]+))\s*\)$/i.exec(value);
        if (!match) return '';
        const src = match[1] || match[2] || match[3];
        if (/^data:/i.test(src)) return src;
        return attempt(() => new URL(src, base || page.location.href).href) || '';
    }

    function backgroundPosition(position, font) {
        const horizontal = k => k === 'left' || k === 'right';
        const vertical = k => k === 'top' || k === 'bottom';
        let [x = '0%', y = 'center'] = position;
        if (vertical(x) || horizontal(y)) [x, y] = [y, x];
        const toLength = value => unit(value, font);

        function offset(word) {
            if (word === 'center') return '50%';
            if (word === 'top' || word === 'left') return 0;
            if (word === 'bottom' || word === 'right') return '100%';
            return toLength(word);
        }

        return [offset(x), offset(y)];
    }

    function placementForBackground(style, index, prefix = 'background-') {
        function layer(name, fallback) {
            const value = style.raw[prefix + name];
            if (!value) return fallback;
            const parts = splitOutside(value, /,/);
            return parts[index % parts.length] || fallback;
        }

        const size = layer('size', 'auto');
        const position = splitOutside(layer('position', '0% 0%'), /\s/);
        const output = {
            position: backgroundPosition(position, style.font),
            repeat: layer('repeat', 'repeat'),
        };
        if (size === 'cover' || size === 'contain') output.fit = size;
        else
            output.size = splitOutside(size, /\s/)
                .slice(0, 2)
                .map(v => unit(v, style.font));
        return output;
    }

    const backdrops = new WeakMap();

    function backdrop(element, url, index = 0) {
        let slots = backdrops.get(element);
        if (!slots) backdrops.set(element, (slots = []));
        let item = slots[index];
        if (item?.url !== url) {
            const state = { url, picture: null };
            slots[index] = state;
            const result = imageSource(url);
            if (result instanceof Promise)
                result.then(p => {
                    if (p && slots[index] === state) {
                        state.picture = p;
                        imageChanged();
                    }
                });
            else if (result) state.picture = result;
            item = state;
        }
        return item.picture;
    }

    function backgroundImage(element, style, box) {
        const value = style.raw['background-image'];
        if (!value) return;
        if (
            /(?:linear|radial)-gradient\(/i.test(value) &&
            style.raw['background-clip'] !== 'text' &&
            style.raw['-webkit-background-clip'] !== 'text'
        )
            backgroundGradients(style, box);
        if (!page.images || !/url\(/i.test(value)) return;
        const layers = splitOutside(value, /,/);
        let count = 0;
        for (let index = 0; index < Math.min(8, layers.length) && count < 3; index++) {
            const url = backgroundSource(layers[index], style.imageBase);
            if (!url) continue;
            count++;
            const picture = backdrop(element, url, index);
            if (!picture) continue;
            const texture = placementForBackground(style, index);
            texture.index = index;
            texture.image = picture.id;
            texture.natural = [picture.width, picture.height];
            (box.textures ??= []).push(texture);
        }
    }

    function maskBackground(element, style, box) {
        const image = style.raw['mask-image'];
        if (
            !style.background ||
            !page.images ||
            style.raw['mask-mode'] === 'luminance' ||
            !image ||
            style.raw['background-image']?.includes('url(')
        )
            return false;
        if (element.childNodes.some(n => n.nodeType === 1 || (n.nodeType === 3 && n.data.trim())))
            return false;
        const url = backgroundSource(image, style.maskBase);
        if (!url) return false;
        const picture = backdrop(element, url);
        if (!picture) return true;
        const texture = placementForBackground(style, 0, 'mask-');
        texture.natural = [picture.width, picture.height];
        texture.image = picture.id;
        texture.mask = style.background;
        box.textures = [texture];
        return true;
    }
