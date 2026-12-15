    const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

    function base64Bytes(value) {
        let s = String(value).replace(/[ \r\n\t\f]/g, '');
        if (s.length % 4 === 0) s = s.replace(/={1,2}$/, '');
        if (s.length % 4 === 1 || /[^A-Za-z0-9+/]/.test(s)) throw new TypeError('Invalid base64 data');
        const out = new Uint8Array(Math.floor((s.length * 3) / 4));
        let bits = 0,
            acc = 0,
            at = 0;
        for (let i = 0; i < s.length; i++) {
            acc = (acc << 6) | alphabet.indexOf(s[i]);
            bits += 6;
            if (bits >= 8) {
                bits -= 8;
                out[at++] = (acc >> bits) & 255;
            }
        }
        return out;
    }

    define('atob', value => {
        const bytes = base64Bytes(value);
        let text = '';
        for (let i = 0; i < bytes.length; i += 512)
            text += String.fromCharCode(...bytes.subarray(i, i + 512));
        return text;
    });
    define('btoa', value => {
        const s = String(value);
        if (/[^\x00-\xff]/.test(s)) throw new TypeError('Expected a binary string');
        let out = '';
        for (let i = 0; i < s.length; i += 3) {
            const n = (s.charCodeAt(i) << 16) | (s.charCodeAt(i + 1) << 8) | s.charCodeAt(i + 2);
            out +=
                alphabet[n >>> 18] +
                alphabet[(n >>> 12) & 63] +
                (i + 1 < s.length ? alphabet[(n >>> 6) & 63] : '=') +
                (i + 2 < s.length ? alphabet[n & 63] : '=');
        }
        return out;
    });
    const dataScript =
        /^data:(?:application|text)\/(?:x-)?(?:java|ecma)script(?:\s*;\s*charset\s*=\s*utf-8)?(?:\s*;\s*base64)?\s*,/i;
    const dataCSS = /^data:text\/css(?:\s*;\s*charset\s*=\s*utf-8)?(?:\s*;\s*base64)?\s*,/i;

    function dataText(url, kind, element, integrity) {
        const permitted =
            kind === 'SCRIPT'
                ? page.scripts && (page.dataScripts || matchesNonce(element)) && dataScript.test(url)
                : kind === 'CSS' && page.dataStyles && !page.noStyle && dataCSS.test(url);
        if (!permitted || url.length > 163900) throw new TypeError('Unsupported inline resource');
        const start = url.indexOf(',');
        const text = decodeURIComponent(url.slice(start + 1).split('#', 1)[0]);
        const value = /;\s*base64\s*$/i.test(url.slice(0, start))
            ? new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(base64Bytes(text))
            : text;
        if (value.includes('\0') || value.length > 122880) throw new TypeError('Invalid inline text');
        return checkedSource(value, integrity).replace(/^\ufeff/, '');
    }
