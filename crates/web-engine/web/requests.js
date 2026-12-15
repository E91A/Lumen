    let nextResource = 0,
        sentResources = 0,
        inlineBytes = 0;
    let activeResource = null;
    const pendingResources = [];
    let scanningResources = true;

    function pump() {
        if (scanningResources || activeResource) return;
        while (pendingResources.length) {
            const entry = pendingResources.shift();
            if (sentResources >= LIMIT.resources || nextResource >= LIMIT.attempts) {
                entry.reject(new RangeError('Resource budget reached'));
                continue;
            }
            entry.id = ++nextResource;
            if (port.request(entry.kind + ' ' + entry.url, entry.id)) {
                sentResources++;
                activeResource = entry;
                return;
            }
            entry.reject(new TypeError('Resource was denied'));
        }
    }

    function enqueueResource(entry) {
        if (pendingResources.length + nextResource >= LIMIT.attempts) {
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
        cache = 'default'
    ) {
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
                  (kind === 'CSS' ||
                      (kind === 'IMAGE' && page.externalImages && !url.search) ||
                      (kind === 'SCRIPT' && page.protected && page.scripts && !url.search)) &&
                  !url.hash &&
                  String(element?.crossOrigin).toLowerCase() !== 'use-credentials'
                : permitNetwork(kind);
            if (
                !permitted ||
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
            if (sentResources >= LIMIT.resources || nextResource >= LIMIT.attempts)
                throw new TypeError('Resource budget reached');
            const entry = {
                kind: external ? 'X' + kind : kind,
                url: address,
                cache,
                priority: kind === 'IMAGE' ? 2 : kind === 'FETCH' ? 1 : 0,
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
        if (!activeResource || activeResource.id !== ticket) return;
        const current = activeResource;
        activeResource = null;
        if (ok && !current.cancelled) {
            try {
                current.accept(
                    type === null
                        ? checkedSource(body, current.integrity)
                        : binaryBody(body, type, current, until, age)
                );
            } catch (reason) {
                current.reject(reason);
            }
        } else if (!current.cancelled) current.reject(new TypeError('Request failed'));
        pump();
        if (page.parsed && !activeResource) paintDeadline = 0;
    }

    define('URL', URL);
    define('URLSearchParams', URLSearchParams);
