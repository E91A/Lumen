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
    const queryOwners = new WeakMap();
    const queries = new WeakMap();

    function serializeQuery(params) {
        const owner = queryOwners.get(params);
        if (!owner || Object.isFrozen(owner)) return;
        const text = params.toString();
        owner._search = text ? '?' + text : '';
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

        append(name, value) {
            super.append(name, value);
            serializeQuery(this);
        }

        delete(name, value) {
            const key = String(name);
            if (value === undefined) super.delete(key);
            else {
                const match = String(value);
                this.items = this.items.filter(([k, v]) => k !== key || v !== match);
            }
            serializeQuery(this);
        }

        has(name, value) {
            const key = String(name);
            if (value === undefined) return super.has(key);
            const match = String(value);
            return this.items.some(([k, v]) => k === key && v === match);
        }

        set(name, value) {
            super.set(name, value);
            serializeQuery(this);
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
            serializeQuery(this);
        }
    }
    class URL {
        constructor(value, base) {
            let url = String(value).trim();
            if (base != null && !/^[a-z][\w+.-]*:/i.test(url)) {
                const b = new URL(String(base));
                if (b._opaque) {
                    if (!url.startsWith('#')) throw new TypeError('Invalid URL');
                    url = b.href.split('#')[0] + url;
                } else {
                    const root = b.origin === 'null' ? b.protocol + '//' + b.host : b.origin;
                    if (url.startsWith('//')) url = b.protocol + url;
                    else if (url.startsWith('/')) url = root + url;
                    else if (url.startsWith('?')) url = root + b.pathname + url;
                    else if (url.startsWith('#')) url = root + b.pathname + b.search + url;
                    else if (!url) url = b.href;
                    else
                        url =
                            root + (b.pathname.slice(0, b.pathname.lastIndexOf('/') + 1) || '/') + url;
                }
            }

            this._opaque = false;
            if (url.startsWith('blob:') && objectURLs.has(url)) {
                this.protocol = 'blob:';
                this.origin = page.location.origin;
                this.host =
                    this.hostname =
                    this.port =
                    this.username =
                    this.password =
                    this._search =
                    this.hash =
                        '';
                this.pathname = url.slice(5);
                this._skipPath = false;

                return;
            }
            const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(url)?.[0].toLowerCase();
            if (
                (scheme === 'data:' && url.length <= LIMIT.inline) ||
                (scheme &&
                    !/^(?:https?|lumen|file|blob|data|javascript|ftp|wss?):$/.test(scheme) &&
                    !url.slice(scheme.length).startsWith('//') &&
                    !/[\x00-\x20\\\x7f]/.test(url) &&
                    url.length <= LIMIT.sheetURL)
            ) {
                const end = url.indexOf('#'),
                    raw = end < 0 ? url : url.slice(0, end);
                const query = raw.indexOf('?');
                this.protocol = scheme;
                this._opaque = true;
                this._skipPath = false;
                this.origin = 'null';
                this.host = this.hostname = this.port = this.username = this.password = '';
                this.pathname = raw.slice(scheme.length, query < 0 ? undefined : query);
                this._search = query < 0 ? '' : raw.slice(query);
                this.hash = end < 0 ? '' : url.slice(end);

                return;
            }
            url = url
                .replace(/^(https:\/\/[a-z0-9.-]+):443(?=\/|\?|#|$)/i, '$1')
                .replace(/^(http:\/\/[a-z0-9.-]+):80(?=\/|\?|#|$)/i, '$1');
            const m = /^([a-z][a-z0-9+.-]*):\/\/([A-Za-z0-9.-]*)(\/[^?#]*)?(\?[^#]*)?(#.*)?$/i.exec(
                url
            );
            if (!m || url.length > LIMIT.sheetURL || /[^\x21-\x7e]|\\/.test(url))
                throw new TypeError('Invalid URL');
            this.protocol = m[1].toLowerCase() + ':';
            const network = /^(?:https?|lumen):$/.test(this.protocol);
            if ((network && !m[2]) || /^(?:file|blob|data|javascript|ftp|wss?):$/.test(this.protocol))
                throw new TypeError('Invalid URL');
            this.host = this.hostname = network ? m[2].toLowerCase() : m[2];
            this.port = this.username = this.password = '';
            this.origin = network ? this.protocol + '//' + this.host : 'null';
            const parts = [];
            for (const part of (m[3] || '/').split('/').slice(1)) {
                if (part === '..') parts.pop();
                else if (part !== '.') parts.push(part);
            }
            this.pathname = !network && !m[3] ? '' : '/' + parts.join('/');
            this.hash = m[5] || '';
            this._search = m[4] || '';
            this._skipPath = this.protocol === 'lumen:' && !m[3];
        }

        get searchParams() {
            let params = queries.get(this);
            if (!params) {
                params = new URLSearchParams(this.search);
                queries.set(this, params);
                if (!Object.isFrozen(this)) queryOwners.set(params, this);
            }
            return params;
        }

        get search() {
            return this._search === '?' ? '' : this._search;
        }

        set search(value) {
            const raw = String(value);
            this._search = raw && !raw.startsWith('?') ? '?' + raw : raw;
            this._search = this._search.replace(/ /g, '%20').replace(/#/g, '%23');
            const params = queries.get(this);
            if (params) params.items = new URLSearchParams(this._search).items;
        }

        get href() {
            const prefix =
                this.protocol === 'blob:' || this._opaque
                    ? this.protocol
                    : this.origin === 'null'
                      ? this.protocol + '//' + this.host
                      : this.origin;
            return prefix + (this._skipPath ? '' : this.pathname) + this._search + this.hash;
        }

        set href(value) {
            const parsed = new URL(value);
            Object.assign(this, parsed);
            const params = queries.get(this);
            if (params) params.items = new URLSearchParams(this._search).items;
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
