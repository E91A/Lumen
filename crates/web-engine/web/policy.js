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
    };
    let allowed = 0,
        nonce = '';
    const approved = new WeakSet(),
        nonceValues = new WeakMap();

    function permissions(mode, fields) {
        const protectedPage = fields[6] === '1';
        allowed = protectedPage ? Number(fields[7]) & 511 : 511;
        nonce = protectedPage ? fields[8] || '' : '';
        page.external = protectedPage && !page.local && fields[9] === '1';
        page.forms = !protectedPage && !page.local && (mode === 'READ' || mode === 'ACTIVE');
        page.images = !!(allowed & (rights.image | rights.dataImage));
        page.dataImages = !!(allowed & rights.dataImage);
        page.dataStyles = !!(allowed & rights.dataStyle);
        page.inlineStyle = !!(allowed & rights.inlineStyle);
        page.scripts =
            (mode === 'ACTIVE' || mode === 'LOCAL') &&
            (!!nonce || !!(allowed & (rights.script | rights.inlineScript | rights.dataScript)));
        page.dataScripts = !!(allowed & rights.dataScript);
        page.handlers = !!(allowed & rights.inlineScript);
    }

    function authorizeNonce(el, raw, duplicate) {
        if (
            !nonce ||
            el.localName !== 'script' ||
            duplicate ||
            raw.includes('<') ||
            el._attributes.nonce !== nonce ||
            Object.values(el._attributes).some(s => /<(?:script|style)/i.test(s))
        )
            return;
        approved.add(el);
        nonceValues.set(el, el._attributes.nonce);
        el._attributes.nonce = '';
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
        if (!el.hasAttribute('src')) return page.handlers || approved.has(el);
        if (dataScript.test(el.src)) return page.dataScripts || approved.has(el);
        if (permitNetwork('SCRIPT')) return true;
        if (!page.external) return false;
        const url = URL.parse(el.src, page.location.href);
        return !!url && url.protocol === 'https:' && url.origin !== page.location.origin;
    }
