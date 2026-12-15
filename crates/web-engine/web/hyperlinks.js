    function linkPart(element, key) {
        const href = element.href;
        const cached = resolvedLinks.get(element);
        let url = cached?.parts;
        if (href && (!url || url.href !== href)) {
            url = URL.parse(href);
            if (cached?.value === href) cached.parts = url;
        }
        if (!href || !url) return key === 'protocol' ? ':' : '';
        return key === 'hash' && url.hash === '#' ? '' : url[key];
    }

    function changePart(element, key, value) {
        const url = URL.parse(element.href);
        if (!url || url.protocol !== 'https:') return;
        const part = String(value);
        if (part.length > 480 || /[\u0000-\u001f\u007f\\]/.test(part)) return;
        switch (key) {
            case 'host':
            case 'hostname':
                if (!/^[a-z0-9.-]+(?::443)?$/i.test(part)) return;
                url.origin = url.protocol + '//' + part;
                break;
            case 'pathname':
                url.pathname = (part.startsWith('/') ? part : '/' + part)
                    .replace(/ /g, '%20')
                    .replace(/\?/g, '%3F')
                    .replace(/#/g, '%23');
                break;
            case 'search':
                url.search = part;
                break;
            case 'hash':
                url.hash = (part && !part.startsWith('#') ? '#' + part : part).replace(/ /g, '%20');
                break;
            default:
                return;
        }
        const href = resolve(url.href);
        if (href) element.href = href;
    }

    for (const type of [HTMLAnchorElement, HTMLAreaElement]) {
        for (const part of [
            'origin',
            'protocol',
            'host',
            'hostname',
            'pathname',
            'search',
            'port',
            'hash',
            'username',
            'password',
        ]) {
            Object.defineProperty(type.prototype, part, {
                configurable: true,
                enumerable: true,
                get() {
                    return linkPart(this, part);
                },
                set:
                    part === 'origin'
                        ? undefined
                        : function (value) {
                              changePart(this, part, value);
                          },
            });
        }
        Object.defineProperty(type.prototype, 'toString', {
            configurable: true,
            writable: true,
            value() {
                return this.href;
            },
        });
    }
