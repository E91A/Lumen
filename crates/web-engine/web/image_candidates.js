    function sourceWidth(element) {
        const sizes = element.getAttribute('sizes');
        if (!sizes || sizes.length > 1024) return page.width;
        for (const size of splitOutside(sizes, ',').slice(0, 16)) {
            const parts = splitOutside(size, /\s/);
            const length = parts.pop()?.toLowerCase();
            if (!length || length.includes('%') || (parts.length && !mediaMatches(parts.join(' '))))
                continue;
            const width =
                length === 'auto'
                    ? Number(element.getAttribute('width'))
                    : unit(length, 16, page.width, 16);
            if (Number.isFinite(width) && width > 0) return Math.min(width, 8192);
        }
        return page.width;
    }

    function imageSet(element, primary = '') {
        const input = element.getAttribute('srcset');
        if (!input || input.length > 8192) return null;
        const tokens = /[^\t\n\f\r ,][^\t\n\f\r ]*/g;
        let mode,
            target = 1,
            slot = 1,
            lower,
            upper,
            seen = 0;
        for (let part; (part = tokens.exec(input)); ) {
            if (++seen > 24) return null;
            let name = part[0],
                descriptor = '';
            if (name.endsWith(',')) {
                name = name.replace(/,+$/, '');
            } else {
                const end = input.indexOf(',', tokens.lastIndex);
                descriptor = input.slice(tokens.lastIndex, end < 0 ? input.length : end).trim();
                tokens.lastIndex = end < 0 ? input.length : end + 1;
            }
            const value = descriptor ? Number(descriptor.slice(0, -1)) : 1;
            const type = descriptor ? descriptor.at(-1) : 'x';
            if (!Number.isFinite(value) || value <= 0) continue;
            if (type === 'w' && /^\d+w$/.test(descriptor) && value <= 8192) {
                if (!mode) {
                    slot = sourceWidth(element);
                    target = Math.min(slot, 640);
                }
            } else if (
                type !== 'x' ||
                (descriptor && !/^(?:\d+|\d*\.\d+)x$/.test(descriptor)) ||
                value > 8
            )
                continue;
            if (mode && mode !== type) return null;
            mode = type;
            if (/\.(?:avif|jxl)(?:[?#]|$)/i.test(name)) continue;
            if (value >= target ? value >= (upper?.value ?? Infinity) : value <= (lower?.value ?? 0))
                continue;
            const src = pictureURL(name);
            if (!src) continue;
            const option = { src, value, density: type === 'w' ? value / slot : value };
            if (value >= target) upper = option;
            else lower = option;
        }
        if (
            mode === 'x' &&
            primary &&
            upper?.value !== 1 &&
            !/\.(?:avif|jxl)(?:[?#]|$)/i.test(primary) &&
            pictureURL(primary)
        )
            return { src: primary, density: 1 };
        if (mode === 'w' && lower && upper?.value > target * 1.5) return lower;
        return upper || lower || null;
    }

    function imageChoice(element) {
        if (element.localName === 'video')
            return { src: (element.getAttribute('poster') || '').trim(), density: 1 };
        const parent = element.parentElement;
        if (parent?.localName === 'picture') {
            let inspected = 0;
            for (const source of parent.childNodes) {
                if (source === element || ++inspected > 48) break;
                if (source.localName !== 'source') continue;
                const mime = source.getAttribute('type')?.trim();
                if (mime && !/^image\/(?:png|jpeg|gif|webp|svg\+xml)$/i.test(mime)) continue;
                const media = source.getAttribute('media')?.trim();
                if (media && (media.length > 512 || !mediaMatches(media))) continue;
                const chosen = imageSet(source);
                if (chosen) return chosen;
            }
        }
        const src = (element.getAttribute('src') || '').trim();
        return imageSet(element, src) || { src, density: 1 };
    }

    function refreshPicture(picture) {
        if (picture?.localName !== 'picture') return;
        for (const node of picture.childNodes) {
            if (node.localName === 'img') {
                updateImage(node, true);
                return;
            }
        }
    }

    function responsiveImages() {
        if (!page.hasImageChoices) return;
        page.pictureCount = 0;
        walkTree(document, node => {
            if (
                node.localName === 'img' &&
                (node.hasAttribute('srcset') || node.parentElement?.localName === 'picture')
            )
                updateImage(node, true);
        });
    }
