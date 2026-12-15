    let nextResource = 0,
        inlineBytes = 0;
    let activeResource = null;
    const pendingResources = [];

    function pump() {
        if (activeResource || !pendingResources.length) return;
        const entry = pendingResources.shift();
        if (port.request(entry.kind + ' ' + entry.url, entry.id)) activeResource = entry;
        else {
            entry.reject(new TypeError('Resource was denied'));
            pump();
        }
    }

    function checkedSource(data, integrity) {
        if (integrity && !port.integrity(data, integrity))
            throw new TypeError('The resource failed its integrity check');
        return data;
    }

    function resource(kind, input, element, integrity = element?.getAttribute('integrity') || '') {
        return new Promise((accept, reject) => {
            if (typeof integrity !== 'string' || integrity.length > 4096 || invalidAssets.has(element))
                throw new TypeError('Invalid integrity metadata');
            const value = String(input).trim();
            if (/^data:/i.test(value)) {
                if (value.length > LIMIT.inline - inlineBytes)
                    throw new RangeError('Inline resource budget exceeded');
                inlineBytes += value.length;
                accept(dataText(value, kind, element, integrity));
                return;
            }
            const url = new URL(value, page.location.href);
            const external = url.origin !== page.location.origin;
            const permitted = external
                ? page.external &&
                  (kind === 'CSS' || (kind === 'SCRIPT' && page.scripts)) &&
                  !url.search &&
                  !url.hash &&
                  String(element?.crossOrigin).toLowerCase() !== 'use-credentials'
                : permitNetwork(kind);
            if (
                !permitted ||
                page.local ||
                url.protocol !== 'https:' ||
                url.href.length > (kind === 'CSS' && !external ? LIMIT.sheetURL : 480) ||
                nextResource >= LIMIT.resources ||
                (kind !== 'CSS' && !(kind === 'IMAGE' && page.images) && !page.scripts)
            )
                throw new TypeError('This request is not allowed');
            pendingResources.push({
                kind: external ? 'X' + kind : kind,
                url: url.href.split('#')[0],
                id: ++nextResource,
                integrity,
                accept,
                reject,
            });
            pump();
        });
    }

    function resourceReady(ticket, ok, body, type = null) {
        if (!activeResource || activeResource.id !== ticket) return;
        const current = activeResource;
        activeResource = null;
        if (ok) {
            try {
                current.accept(
                    type === null
                        ? checkedSource(body, current.integrity)
                        : binaryBody(body, type, current)
                );
            } catch (reason) {
                current.reject(reason);
            }
        } else current.reject(new TypeError('Request failed'));
        pump();
    }

    define('URL', URL);
    define('URLSearchParams', URLSearchParams);
