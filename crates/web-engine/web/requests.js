    let nextResource = 0,
        sentResources = 0,
        moduleAttempts = 0,
        smallAttempts = 0,
        thumbnailAttempts = 0,
        catalogAttempts = 0,
        inlineBytes = 0;
    let queueDependencies = true;
    const activeRequests = new Map();
    let activeResource = null;
    const pendingResources = [];
    let scanningResources = true;

    const moduleRequest = kind => kind === 'MODULE' || kind === 'XMODULE';
    const smallAsset = kind => kind === 'ICON' || kind === 'STYLE';

    function componentStyle(kind, url) {
        return (
            kind === 'CSS' &&
            page.scripts &&
            page.parsed &&
            moduleAttempts > 0 &&
            sentResources >= LIMIT.resources &&
            url.endsWith('.css') &&
            !/[?#%]/.test(url)
        );
    }

    const ordinaryAttempts = () =>
        nextResource - moduleAttempts - smallAttempts - thumbnailAttempts - catalogAttempts;

    function exhausted(kind) {
        if (kind === 'XCATALOG') return catalogAttempts >= (activated ? 4 : 2);
        if (moduleRequest(kind)) return moduleAttempts >= LIMIT.modules;
        if (smallAsset(kind)) return smallAttempts >= LIMIT.smallAssets;
        if (kind === 'XTHUMB') return thumbnailAttempts >= LIMIT.thumbnails;
        return sentResources >= LIMIT.resources || ordinaryAttempts() >= LIMIT.attempts;
    }

    function pump() {
        if (scanningResources) return;
        while (pendingResources.length && activeRequests.size < LIMIT.transfers) {
            const entry = pendingResources[0];
            if (componentStyle(entry.kind, entry.url)) entry.kind = 'STYLE';
            if (
                activeResource &&
                (activeResource.kind !== entry.kind ||
                    (entry.kind !== 'MODULE' && entry.kind !== 'CSS'))
            )
                return;
            pendingResources.shift();
            if (exhausted(entry.kind)) {
                entry.reject(new RangeError('Resource budget reached'));
                continue;
            }
            entry.id = ++nextResource;
            const dependency = moduleRequest(entry.kind);
            if (dependency) moduleAttempts++;
            if (smallAsset(entry.kind)) smallAttempts++;
            if (entry.kind === 'XTHUMB') thumbnailAttempts++;
            if (entry.kind === 'XCATALOG') catalogAttempts++;
            if (port.request(entry.kind + ' ' + entry.url, entry.id)) {
                if (ordinaryRequest(entry.kind)) sentResources++;
                activeRequests.set(entry.id, entry);
                activeResource ??= entry;
                continue;
            }
            if (entry.kind === 'MODULE') queueDependencies = false;
            entry.reject(new TypeError('Resource was denied'));
        }
    }

    function ordinaryRequest(kind) {
        return !moduleRequest(kind) && !smallAsset(kind) && kind !== 'XCATALOG' && kind !== 'XTHUMB';
    }

    function enqueueResource(entry) {
        const attempted = ordinaryRequest(entry.kind) ? ordinaryAttempts() : 0;
        if (pendingResources.length + attempted >= LIMIT.attempts) {
            if (!pendingResources.length || pendingResources.at(-1).priority <= entry.priority)
                throw new RangeError('Resource budget reached');
            pendingResources.pop().reject(new RangeError('Resource budget reached'));
        }
        let index = pendingResources.length;
        while (index && pendingResources[index - 1].priority > entry.priority) --index;
        pendingResources.splice(index, 0, entry);
        pump();
    }

    function checkedSource(data, integrity) {
        if (integrity && !port.integrity(data, integrity))
            throw new TypeError('The resource failed its integrity check');
        return data;
    }

    function resource(
        kind,
        input,
        element,
        integrity = element?.getAttribute('integrity') || '',
        signal,
        cache = 'default',
        cors = false,
        metadata
    ) {
        return new Promise((accept, reject) => {
            const library = kind === 'XMODULE';
            const dependency = moduleRequest(kind);
            const icon = kind === 'ICON';
            const thumbnail = kind === 'XTHUMB';
            if (dependency) kind = 'SCRIPT';
            if (icon || thumbnail) kind = 'IMAGE';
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
                  (kind === 'CSS' ||
                      (kind === 'FETCH' && cors && publicCatalog(url)) ||
                      (kind === 'IMAGE' && page.externalImages && !url.search) ||
                      (kind === 'SCRIPT' &&
                          page.protected &&
                          page.scripts &&
                          (library ? libraryURLs.has(url.href) : !url.search))) &&
                  !url.hash &&
                  String(element?.crossOrigin).toLowerCase() !== 'use-credentials'
                : permitNetwork(kind);
            if (
                !permitted ||
                (thumbnail && (!external || url.origin !== libraryOrigin || !page.scripts)) ||
                page.local ||
                url.protocol !== 'https:' ||
                url.href.length > (kind === 'CSS' && !external ? LIMIT.sheetURL : 480) ||
                (kind !== 'CSS' && !(kind === 'IMAGE' && page.images) && !page.scripts)
            )
                throw new TypeError('This request is not allowed');
            const address = url.href.split('#')[0];
            if (kind === 'FETCH') {
                const match = freshImage(address, cache, integrity);
                if (match) {
                    accept(match);
                    return;
                }
            }
            const separate =
                dependency && !external && !/[?#%]/.test(url.href) && /\.m?js$/.test(url.href);
            let request = kind;
            if (thumbnail) request = 'XTHUMB';
            else if (external)
                request = library ? 'XMODULE' : kind === 'FETCH' ? 'XCATALOG' : 'X' + kind;
            else if (separate) request = 'MODULE';
            else if (icon) request = 'ICON';
            if (componentStyle(request, url.href)) request = 'STYLE';
            if (exhausted(request)) throw new TypeError('Resource budget reached');
            const entry = {
                kind: request,
                url: address,
                cache,
                metadata,
                priority:
                    kind === 'IMAGE'
                        ? element?.localName === 'video' ||
                          element?.getAttribute('fetchpriority') === 'high'
                            ? 0
                            : 2
                        : kind === 'FETCH'
                          ? 1
                          : 0,
                integrity,
                accept,
                reject,
            };
            if (signal) {
                signal.throwIfAborted();
                const cancel = () => {
                    const index = pendingResources.indexOf(entry);
                    if (index !== -1) pendingResources.splice(index, 1);
                    entry.cancelled = true;
                    reject(signal.reason);
                };
                signal.addEventListener('abort', cancel, { once: true });
                const release = () => signal.removeEventListener('abort', cancel);
                entry.accept = value => {
                    release();
                    accept(value);
                };
                entry.reject = reason => {
                    release();
                    reject(reason);
                };
                try {
                    enqueueResource(entry);
                } catch (error) {
                    entry.reject(error);
                }
            } else enqueueResource(entry);
        });
    }

    function resourceReady(ticket, ok, body, type = null, until = 0, age = 0) {
        const current = activeRequests.get(ticket);
        if (!current) return;
        activeRequests.delete(ticket);
        if (!ok && current.kind === 'MODULE') queueDependencies = false;
        if (current === activeResource)
            activeResource = activeRequests.size ? activeRequests.values().next().value : null;
        if (ok && !current.cancelled) {
            try {
                if (
                    type === 'application/json' &&
                    current.kind === 'FETCH' &&
                    typeof body === 'string'
                ) {
                    if (current.metadata) current.metadata.json = true;
                    type = null;
                }
                const value =
                    type === null
                        ? checkedSource(body, current.integrity)
                        : binaryBody(body, type, current, until, age);
                if (current.kind === 'XIMAGE' && type) rememberAssetHost(current.url);
                current.accept(value);
            } catch (reason) {
                current.reject(reason);
            }
        } else if (!current.cancelled) current.reject(new TypeError('Request failed'));
        pump();
        if (pendingThumbnails.size && current.kind === 'XIMAGE') dirty();
        if (page.parsed && !activeResource) paintDeadline = 0;
    }

    define('URL', URL);
    define('URLSearchParams', URLSearchParams);
