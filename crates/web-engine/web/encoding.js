    const scalarString = Function.call.bind(String.prototype.toWellFormed);

    class TextEncoder {
        get encoding() {
            return 'utf-8';
        }

        encodeInto(input, output) {
            if (!(output instanceof Uint8Array)) throw new TypeError('Expected Uint8Array');
            const s = String(input);
            let read = 0,
                written = 0;
            while (read < s.length) {
                let cp = s.codePointAt(read);
                if (cp >= 0xd800 && cp <= 0xdfff) cp = 0xfffd;
                const len = cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
                if (written + len > output.length) break;
                if (len === 1) output[written++] = cp;
                else {
                    const shift = (len - 1) * 6;
                    output[written++] = (len === 2 ? 0xc0 : len === 3 ? 0xe0 : 0xf0) | (cp >> shift);
                    for (let n = shift - 6; n >= 0; n -= 6) output[written++] = 0x80 | ((cp >> n) & 63);
                }
                read += len === 4 ? 2 : 1;
            }
            return { read, written };
        }

        encode(input = '') {
            const s = String(input);
            if (s.length >= 256 && s.length <= 1024 * 1024 && port.encodeUTF8)
                return port.encodeUTF8(scalarString(s));
            const out = new Uint8Array(/^[\x00-\x7f]*$/.test(s) ? s.length : s.length * 3);
            const { written } = this.encodeInto(s, out);
            return written === out.length ? out : out.slice(0, written);
        }
    }
    class TextDecoder {
        constructor(label = 'utf-8', options = {}) {
            if (
                !/^(utf-?8|unicode-1-1-utf-8|unicode11utf8|unicode20utf8|x-unicode20utf8)$/i.test(
                    String(label).trim()
                )
            )
                throw new RangeError('Only UTF-8 text is supported');
            this._fatal = !!options.fatal;
            this._ignore = !!options.ignoreBOM;
            this._reset();
        }

        get encoding() {
            return 'utf-8';
        }

        get fatal() {
            return this._fatal;
        }

        get ignoreBOM() {
            return this._ignore;
        }

        _reset() {
            this._needed = 0;
            this._first = true;
            this._min = 0x80;
            this._max = 0xbf;
        }

        decode(input = new Uint8Array(), options = {}) {
            const view = ArrayBuffer.isView(input)
                ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength)
                : input instanceof ArrayBuffer
                  ? new Uint8Array(input)
                  : null;
            if (!view) throw new TypeError('Expected an array buffer');
            const stream = !!options?.stream;
            if (!this._needed && view.length >= 256 && view.length <= 1024 * 1024 && port.decodeUTF8) {
                const text = port.decodeUTF8(view);
                if (text !== undefined) {
                    const skip = this._first && !this._ignore && text.charCodeAt(0) === 0xfeff;
                    this._first = false;
                    if (!stream) this._reset();
                    return skip ? text.slice(1) : text;
                }
            }
            let out = '';
            const emit = cp => {
                if (cp !== 0xfeff || !this._first || this._ignore) out += String.fromCodePoint(cp);
                this._first = false;
            };
            const error = () => {
                if (this._fatal) {
                    this._reset();
                    throw new TypeError('Malformed UTF-8');
                }
                emit(0xfffd);
            };
            for (let i = 0; i < view.length; i++) {
                const b = view[i];
                if (this._needed) {
                    const invalid = b < this._min || b > this._max;
                    this._min = 0x80;
                    this._max = 0xbf;
                    if (invalid) {
                        this._needed = 0;
                        error();
                        i--;
                    } else {
                        this._point = (this._point << 6) | (b & 63);
                        if (!--this._needed) emit(this._point);
                    }
                } else if (b < 128) emit(b);
                else if (b < 0xc2 || b > 0xf4) error();
                else {
                    this._needed = b < 0xe0 ? 1 : b < 0xf0 ? 2 : 3;
                    this._point = b & (0x3f >> this._needed);
                    if (b === 0xe0) this._min = 0xa0;
                    if (b === 0xed) this._max = 0x9f;
                    if (b === 0xf0) this._min = 0x90;
                    if (b === 0xf4) this._max = 0x8f;
                }
            }
            if (!stream) {
                if (this._needed) error();
                this._reset();
            }
            return out;
        }
    }
    define('TextEncoder', TextEncoder);
    define('TextDecoder', TextDecoder);
