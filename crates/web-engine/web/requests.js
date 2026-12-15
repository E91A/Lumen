    class StringPairs {
        constructor() {
            this.items = [];
        }

        entry(value) {
            return String(value);
        }

        append(k, v, filename = undefined) {
            this.items.push([String(k), this.entry(v, filename)]);
        }

        delete(k) {
            this.items = this.items.filter(([name]) => name !== k);
        }

        set(k, v, filename = undefined) {
            const key = String(k),
                value = this.entry(v, filename);
            const first = this.items.findIndex(([name]) => name === key);
            if (first < 0) this.items.push([key, value]);
            else {
                this.items[first][1] = value;
                this.items = this.items.filter(([name], i) => i === first || name !== key);
            }
        }

        get(k) {
            return this.items.find(([name]) => name === k)?.[1] ?? null;
        }

        getAll(k) {
            return this.items.filter(([name]) => name === k).map(e => e[1]);
        }

        has(k) {
            return this.get(k) !== null;
        }

        entries() {
            return this.items[Symbol.iterator]();
        }

        *keys() {
            for (const [k] of this.items) yield k;
        }

        *values() {
            for (const [, v] of this.items) yield v;
        }

        forEach(fn, thisArg) {
            for (const [k, v] of this.items) fn.call(thisArg, v, k, this);
        }

        [Symbol.iterator]() {
            return this.entries();
        }
    }
    class URLSearchParams extends StringPairs {
        constructor(source = '') {
            super();
            if (typeof source === 'string') {
                const decode = v => attempt(() => decodeURIComponent(v.replace(/\+/g, ' '))) ?? '';
                for (const pair of source.replace(/^\?/, '').split('&')) {
                    if (!pair) continue;
                    const [key, ...value] = pair.split('=');
                    this.append(decode(key), decode(value.join('=')));
                }
            } else {
                for (const [k, v] of source?.[Symbol.iterator] ? source : Object.entries(source))
                    this.append(k, v);
            }
        }

        toString() {
            return this.items
                .map(p =>
                    p
                        .map(v =>
                            encodeURIComponent(v)
                                .replace(
                                    /[!'()~]/g,
                                    c => '%' + c.charCodeAt(0).toString(16).toUpperCase()
                                )
                                .replace(/%20/g, '+')
                        )
                        .join('=')
                )
                .join('&');
        }

        get size() {
            return this.items.length;
        }

        sort() {
            this.items.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
        }
    }
    class URL {
        constructor(value, base) {
            let url = String(value).trim();
            if (base != null && !/^[a-z][\w+.-]*:/i.test(url)) {
                const b = new URL(String(base));
                if (url.startsWith('//')) url = b.protocol + url;
                else if (url.startsWith('/')) url = b.origin + url;
                else if (url.startsWith('?')) url = b.origin + b.pathname + url;
                else if (url.startsWith('#')) url = b.origin + b.pathname + b.search + url;
                else if (!url) url = b.href;
                else url = b.origin + b.pathname.slice(0, b.pathname.lastIndexOf('/') + 1) + url;
            }

            if (/^data:/i.test(url) && url.length <= LIMIT.inline) {
                const end = url.indexOf('#'),
                    raw = end < 0 ? url : url.slice(0, end);
                const query = raw.indexOf('?');
                this.protocol = 'data:';
                this.origin = 'null';
                this.host = this.hostname = this.port = this.username = this.password = '';
                this.pathname = raw.slice(5, query < 0 ? undefined : query);
                this.search = query < 0 ? '' : raw.slice(query);
                this.hash = end < 0 ? '' : url.slice(end);
                this.searchParams = new URLSearchParams(this.search);
                this.href = 'data:' + this.pathname + this.search + this.hash;
                return;
            }
            const m = /^(https|lumen):\/\/([A-Za-z0-9.-]+)(\/[^?#]*)?(\?[^#]*)?(#.*)?$/i.exec(url);
            if (!m || url.length > LIMIT.sheetURL || /[^\x21-\x7e]|\\/.test(url))
                throw new TypeError('Invalid URL');
            this.protocol = m[1].toLowerCase() + ':';
            this.host = this.hostname = m[2].toLowerCase();
            this.port = this.username = this.password = '';
            this.origin = this.protocol + '//' + this.host;
            const parts = [];
            for (const part of (m[3] || '/').split('/').slice(1)) {
                if (part === '..') parts.pop();
                else if (part !== '.') parts.push(part);
            }
            this.pathname = '/' + parts.join('/');
            this.hash = m[5] || '';
            this.search = m[4] || '';
            this.searchParams = new URLSearchParams(this.search);
            this.href =
                this.origin +
                (this.protocol === 'lumen:' && !m[3] ? '' : this.pathname) +
                this.search +
                this.hash;
        }

        toString() {
            return this.href;
        }

        toJSON() {
            return this.href;
        }

        static canParse(value, base) {
            return !!attempt(() => new URL(value, base));
        }

        static parse(value, base) {
            return attempt(() => new URL(value, base)) || null;
        }
    }

    function resolve(value, limit = 480) {
        const u = attempt(() => new URL(value, page.location.href));
        if (
            !u ||
            u.href.length > limit ||
            !(u.protocol === 'https:' || (page.local && u.protocol === 'lumen:'))
        )
            return '';
        return u.href;
    }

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

    function resourceReady(ticket, ok, body) {
        if (!activeResource || activeResource.id !== ticket) return;
        const current = activeResource;
        activeResource = null;
        if (ok) {
            try {
                current.accept(checkedSource(body, current.integrity));
            } catch (reason) {
                current.reject(reason);
            }
        } else current.reject(new TypeError('Request failed'));
        pump();
    }

    class Response {
        constructor(text) {
            this._text = String(text);
            this.status = 200;
            this.ok = true;
            this.bodyUsed = false;
        }

        async text() {
            if (this.bodyUsed) throw new TypeError('Body consumed');
            this.bodyUsed = true;
            return this._text;
        }

        async json() {
            return parseJSON(await this.text());
        }
    }
    define('URL', URL);
    define('URLSearchParams', URLSearchParams);
    define('Response', Response);
    define('fetch', async (url, options = {}) => {
        if (
            String(options.method || 'GET').toUpperCase() !== 'GET' ||
            options.body != null ||
            options.credentials === 'include' ||
            options.headers != null
        )
            throw new TypeError('Only uncredentialed GET is supported');
        return new Response(await resource('FETCH', url, undefined, options.integrity ?? ''));
    });
