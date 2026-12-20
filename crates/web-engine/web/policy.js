    const rights = {
        sheet: 1,
        inlineStyle: 2,
        dataStyle: 4,
        image: 8,
        dataImage: 16,
        script: 32,
        inlineScript: 64,
        dataScript: 128,
        fetch: 256,
        evaluate: 512,
        hash: 1024,
        workerBlob: 2048,
    };
    let allowed = 0,
        nonce = '',
        digest = '';
    const invalidAssets = new WeakSet();
    const invalidNonces = new WeakSet(),
        nonceValues = new WeakMap();

    function permissions(mode, fields) {
        const protectedPage = fields[6] === '1';
        page.protected = protectedPage;
        allowed = protectedPage ? Number(fields[7]) & 4095 : 1023 | rights.workerBlob;
        const proof = protectedPage ? fields[8] || '' : '';
        digest = allowed & rights.hash ? proof : '';
        nonce = allowed & rights.hash ? '' : proof;
        page.canRun = mode === 'READ' || mode === 'ACTIVE';
        page.canLoadExternal = fields[10] === '1';
        page.external = !page.local && page.canLoadExternal && fields[9] === '1';
        page.forms = !protectedPage && !page.local && (mode === 'READ' || mode === 'ACTIVE');
        page.externalImages = page.external && fields[11] === '1';
        page.images = page.externalImages || !!(allowed & (rights.image | rights.dataImage));
        page.dataImages = !!(allowed & rights.dataImage);
        page.dataStyles = !!(allowed & rights.dataStyle);
        page.inlineStyle = !!(allowed & rights.inlineStyle);
        page.scripts =
            (mode === 'ACTIVE' || mode === 'LOCAL') &&
            (!!proof || !!(allowed & (rights.script | rights.inlineScript | rights.dataScript)));
        if (page.scripts && !(allowed & rights.evaluate)) port.blockCompilation();
        page.dataScripts = !!(allowed & rights.dataScript);
        page.handlers = !proof && !!(allowed & rights.inlineScript);
    }

    function trackerBootstrap(text) {
        if (page.local || text.length > 8192) return false;
        return (
            (text.includes('go-mpulse.net') &&
                text.includes('BOOMR') &&
                text.includes('_boomrl') &&
                text.includes('.contentWindow')) ||
            (text.includes('googletagmanager.com/gtm.js') &&
                text.includes('gtm.start') &&
                text.includes('dataLayer'))
        );
    }

    function readNonce(el, invalid) {
        if (invalid && nonce && el.localName === 'script') invalidNonces.add(el);
        const value = el._attributes.nonce;
        if (value === undefined) return;
        nonceValues.set(el, value);
        concealNonce(el);
    }

    function concealNonce(el) {
        if (page.protected && el._attributes.nonce !== undefined) el._attributes.nonce = '';
    }

    function matchesNonce(el) {
        if (!nonce || nonceValues.get(el) !== nonce || invalidNonces.has(el)) return false;
        const markup = /<(?:link|script|style)/i;
        for (const [k, v] of Object.entries(el._attributes)) {
            if (markup.test(k) || markup.test(v)) return false;
        }
        return true;
    }

    function permitNetwork(kind) {
        switch (kind) {
            case 'CSS':
                return !!(allowed & rights.sheet);
            case 'IMAGE':
                return !!(allowed & rights.image);
            case 'SCRIPT':
                return page.scripts && !!(allowed & rights.script);
            case 'FETCH':
                return page.scripts && !!(allowed & rights.fetch);
        }
        return false;
    }

    function permittedScript(el, url, text) {
        if (!page.scripts) return false;
        if (url === null)
            return page.handlers || matchesNonce(el) || (!!digest && port.integrity(text, digest));
        if (!url) return false;
        if (dataScript.test(url)) return page.dataScripts || matchesNonce(el);
        if (permitNetwork('SCRIPT')) return true;
        if (!page.external) return false;
        const address = URL.parse(url, page.location.href);
        return !!address && address.protocol === 'https:' && address.origin !== page.location.origin;
    }
