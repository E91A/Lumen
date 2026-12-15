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
    };
    let allowed = 0,
        nonce = '';
    const invalidAssets = new WeakSet();
    const invalidNonces = new WeakSet(),
        nonceValues = new WeakMap();

    function permissions(mode, fields) {
        const protectedPage = fields[6] === '1';
        page.protected = protectedPage;
        allowed = protectedPage ? Number(fields[7]) & 1023 : 1023;
        nonce = protectedPage ? fields[8] || '' : '';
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
            (!!nonce || !!(allowed & (rights.script | rights.inlineScript | rights.dataScript)));
        if (page.scripts && !(allowed & rights.evaluate)) port.blockCompilation();
        page.dataScripts = !!(allowed & rights.dataScript);
        page.handlers = !!(allowed & rights.inlineScript);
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

    function permittedScript(el) {
        if (!page.scripts) return false;
        if (!el.hasAttribute('src')) return page.handlers || matchesNonce(el);
        if (dataScript.test(el.src)) return page.dataScripts || matchesNonce(el);
        if (permitNetwork('SCRIPT')) return true;
        if (!page.external) return false;
        const url = URL.parse(el.src, page.location.href);
        return !!url && url.protocol === 'https:' && url.origin !== page.location.origin;
    }
