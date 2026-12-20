    const pendingThumbnails = new Map();

    function deferThumbnail(element, state, complete) {
        if (
            !scanningResources ||
            !page.protected ||
            !page.images ||
            !page.scripts ||
            !page.external ||
            !page.externalImages ||
            pendingThumbnails.size >= LIMIT.thumbnails ||
            element.parentElement?.localName !== 'picture' ||
            element.hasAttribute('width') ||
            element.hasAttribute('height') ||
            element.hasAttribute('srcset') ||
            element.getAttribute('alt') !== '' ||
            element.getAttribute('decoding') !== 'async' ||
            !/^object-fit\s*:\s*(cover|contain);?$/.test(element.getAttribute('style')?.trim() || '') ||
            String(element.crossOrigin).toLowerCase() === 'use-credentials' ||
            state.src.length > 256
        )
            return false;
        const url = URL.parse(state.src, page.location.href);
        if (
            !url ||
            url.protocol !== 'https:' ||
            !staticHost(url) ||
            url.hash ||
            url.search ||
            !/^\/(?:img|images|icons|assets)\/[\w./-]+\.(?:webp|png|jpe?g)$/.test(url.pathname)
        )
            return false;
        pendingThumbnails.set(element, { state, complete, url });
        return true;
    }

    function thumbnailBox(element) {
        if (!element._computed || !element.isConnected) return 0;
        let parent = element.parentElement;
        for (let i = 0; i < 4 && parent; ++i, parent = parent.parentElement) {
            if (!['picture', 'div', 'span'].includes(parent.localName)) break;
            const size = parent._computed?.geometry?.size;
            if (size && typeof size[0] === 'number' && size[0] === size[1])
                return size[0] >= 16 && size[0] <= 128 ? Math.ceil(size[0]) : 0;
        }
        return 0;
    }

    function loadThumbnails() {
        if (!pendingThumbnails.size || !page.parsed) return;
        if (
            !libraryOrigin &&
            (activeResource?.kind === 'XIMAGE' || pendingResources.some(r => r.kind === 'XIMAGE'))
        )
            return;
        const requests = new Map();
        for (const [element, { state, complete, url }] of pendingThumbnails) {
            if (pictureNodes.get(element) !== state) continue;
            const edge = thumbnailBox(element);
            if (url.origin !== libraryOrigin || !edge) {
                Promise.resolve(null).then(complete);
                continue;
            }
            state.url = url.href;
            let response = requests.get(url.href);
            if (!response) {
                response = resource('XTHUMB', url.href, element, '')
                    .then(bytes => decodeImage(bytes, false, false, edge))
                    .catch(() => null);
                requests.set(url.href, response);
            }
            const pending = response.then(complete);
            if (element.getAttribute('loading') !== 'lazy') holdLoad(pending);
        }
        pendingThumbnails.clear();
    }
