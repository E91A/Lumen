    const libraryURLs = new Set();
    let libraryOrigin = '';
    let libraryDirectory = '';
    let librarySize = 0;
    let activated = false;

    function staticHost(url) {
        const site = page.location.hostname.replace(/^www\./, '');
        return ['assets', 'static', 'cdn'].some(name => url.hostname === name + '.' + site);
    }

    function rememberAssetHost(address) {
        if (libraryOrigin || !page.protected || !page.scripts || !page.externalImages) return;
        const url = new URL(address);
        if (staticHost(url)) libraryOrigin = url.origin;
    }

    function componentModule(url, base) {
        if (
            !activated ||
            !moduleAttempts ||
            !page.external ||
            !page.scripts ||
            !permitNetwork('SCRIPT') ||
            !libraryOrigin ||
            url.origin !== libraryOrigin ||
            url.hash ||
            !moduleText.has(base) ||
            (url.search && !/^\?v=\d{10}(?:\d{3})?$/.test(url.search))
        )
            return false;
        if (libraryURLs.has(url.href)) return true;
        if (libraryURLs.size >= 12) return false;
        if (libraryDirectory) {
            if (!libraryURLs.has(base) || !url.pathname.startsWith(libraryDirectory)) return false;
            const file = url.pathname.slice(libraryDirectory.length);
            if (!/^(?:assets\/)?[\w-]{1,150}[-.][\w-]{6,32}\.m?js$/.test(file)) return false;
        } else {
            if (URL.parse(base)?.origin !== page.location.origin) return false;
            const entry =
                /^(\/(?:lib|assets|dist|static)\/[\w-]{1,64}\/)(?:remoteEntry|main|index)\.m?js$/.exec(
                    url.pathname
                );
            if (!entry) return false;
            libraryDirectory = entry[1];
        }
        libraryURLs.add(url.href);
        return true;
    }
