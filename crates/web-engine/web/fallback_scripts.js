    let scriptInsertion = null;
    let fallbackCount = 0;

    function fallbackScript(markup) {
        const tag = /^<script[\t\n\f\r ]+([^<>]+)>\s*<\/script\s*>$/i.exec(markup.trim());
        if (!tag) return null;
        const attributes = Object.create(null);
        const pattern = /([a-z]+)\s*=\s*(?:"([^"]*)"|'([^']*)')(?:\s+|$)/iy;
        while (pattern.lastIndex < tag[1].length) {
            const match = pattern.exec(tag[1]);
            if (!match) return null;
            const key = match[1].toLowerCase();
            if (!['src', 'integrity', 'type'].includes(key) || key in attributes) return null;
            attributes[key] = match[2] ?? match[3];
        }
        const src = attributes.src;
        if (
            !src ||
            src.length > 480 ||
            !/^(?:https:\/\/[a-z0-9.-]+(?::443)?)?\/?[\w.-][\w./-]*\.js$/i.test(src) ||
            src.includes('..') ||
            URL.parse(src, page.location.href)?.origin !== page.location.origin ||
            (attributes.type && !/^(?:text|application)\/javascript$/i.test(attributes.type))
        )
            return null;
        const el = new HTMLScriptElement('script');
        for (const key of Object.keys(attributes)) el.setAttribute(key, attributes[key]);
        return el;
    }

    function writeFallback(...parts) {
        const state = scriptInsertion;
        if (
            !state ||
            this !== document ||
            fallbackCount >= 8 ||
            scriptCount >= LIMIT.scripts ||
            !parts.length ||
            parts.length > 8 ||
            !permitNetwork('SCRIPT')
        )
            return;
        let markup = '';
        for (const part of parts) {
            if (typeof part !== 'string' || part.length > 1024 - markup.length) return;
            markup += part;
        }
        const el = fallbackScript(markup);
        const tail = state.tail;
        if (!el || !tail.isConnected || tail.ownerDocument !== document) return;
        fallbackCount++;
        queueScript(el, state.batch);
        tail.parentNode.insertBefore(el, tail.nextSibling);
        state.tail = el;
    }

    Document.prototype.write = writeFallback;
    Document.prototype.writeln = writeFallback;
