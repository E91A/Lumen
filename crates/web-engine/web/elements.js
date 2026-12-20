    class DOMStringMap {
        get [Symbol.toStringTag]() {
            return 'DOMStringMap';
        }
    }

    const datasetOwners = new WeakMap();

    function dataAttribute(key) {
        return 'data-' + hyphen(key);
    }

    const datasetHandler = {
        get(target, key) {
            if (typeof key !== 'string') return target[key];
            return datasetOwners.get(target).getAttribute(dataAttribute(key)) ?? target[key];
        },
        set(target, key, value) {
            if (typeof key !== 'string') return Reflect.set(target, key, value);
            if (/-[a-z]/.test(key)) throw new SyntaxError('Invalid dataset key');
            datasetOwners.get(target).setAttribute(dataAttribute(key), value);
            return true;
        },
        has(target, key) {
            return (
                key in target ||
                (typeof key === 'string' && datasetOwners.get(target).hasAttribute(dataAttribute(key)))
            );
        },
        ownKeys(target) {
            return [
                ...Reflect.ownKeys(target),
                ...Object.keys(datasetOwners.get(target)._attributes)
                    .filter(k => k.startsWith('data-'))
                    .map(k => camel(k.slice(5))),
            ];
        },
        deleteProperty(target, key) {
            const owner = datasetOwners.get(target);
            if (typeof key !== 'string' || !owner.hasAttribute(dataAttribute(key)))
                return Reflect.deleteProperty(target, key);
            owner.removeAttribute(dataAttribute(key));
            return true;
        },
        getOwnPropertyDescriptor(target, key) {
            if (typeof key === 'string') {
                const value = datasetOwners.get(target).getAttribute(dataAttribute(key));
                if (value !== null)
                    return { configurable: true, enumerable: true, writable: true, value };
            }
            return Reflect.getOwnPropertyDescriptor(target, key);
        },
    };

    function datasetFor(el) {
        const target = new DOMStringMap();
        datasetOwners.set(target, el);
        return new Proxy(target, datasetHandler);
    }

    class HTMLScriptElement extends HTMLElement {
        get text() {
            return this.textContent;
        }

        set text(value) {
            this.textContent = value;
        }

        static supports(type) {
            return ['classic', 'module', 'importmap'].includes(type);
        }
    }
    class HTMLStyleElement extends HTMLElement {}
    class HTMLLinkElement extends HTMLElement {}
    class HTMLFormElement extends HTMLElement {}
    class HTMLFieldSetElement extends HTMLElement {}
    class HTMLOptGroupElement extends HTMLElement {}
    class HTMLDetailsElement extends HTMLElement {}
    class HTMLIFrameElement extends HTMLElement {
        get contentWindow() {
            return null;
        }

        get contentDocument() {
            return null;
        }
    }
    class HTMLDivElement extends HTMLElement {}
    class HTMLSpanElement extends HTMLElement {}
    class HTMLTextAreaElement extends HTMLElement {}
    class HTMLImageElement extends HTMLElement {}
    class HTMLMediaElement extends HTMLElement {
        get textTracks() {
            return captionAPI().tracksFor(this);
        }

        get paused() {
            return true;
        }

        get readyState() {
            return 0;
        }

        get currentSrc() {
            return '';
        }

        canPlayType() {
            return '';
        }

        play() {
            return Promise.reject(new DOMException('Playback unavailable', 'NotSupportedError'));
        }

        pause() {}
    }

    class HTMLAudioElement extends HTMLMediaElement {}
    class HTMLVideoElement extends HTMLMediaElement {
        get poster() {
            const value = this.getAttribute('poster');
            return value ? URL.parse(value, this.baseURI)?.href || value : '';
        }

        set poster(value) {
            this.setAttribute('poster', value);
        }
    }

    class HTMLCanvasElement extends HTMLElement {
        get width() {
            return canvasSize(this, 'width', 300);
        }

        set width(n) {
            this.setAttribute('width', Number(n) >>> 0);
        }

        get height() {
            return canvasSize(this, 'height', 150);
        }

        set height(n) {
            this.setAttribute('height', Number(n) >>> 0);
        }

        getContext(type, options) {
            return context2D(this, type, options);
        }
    }

    class HTMLLabelElement extends HTMLElement {
        get control() {
            return labeledControl(this);
        }
    }
    class HTMLInputElement extends HTMLElement {
        get indeterminate() {
            return !!this._indeterminate;
        }

        set indeterminate(value) {
            this._indeterminate = !!value;
        }
    }
    const svgNamespace = 'http://www.w3.org/2000/svg';
    class SVGElement extends Element {
        constructor(name) {
            super(name);
            this._ns = svgNamespace;
            this.nodeName = String(name);
        }

        get ownerSVGElement() {
            return this.parentElement?.closest('svg') || null;
        }
    }
    class SVGSVGElement extends SVGElement {}
    class SVGAElement extends SVGElement {
        get href() {
            const value = this.getAttribute('href') || this.getAttribute('xlink:href') || '';
            return { baseVal: value, animVal: value };
        }
    }

    function makeVector(name) {
        if (String(name) === 'a') return new SVGAElement(name);
        return String(name) === 'svg' ? new SVGSVGElement(name) : new SVGElement(name);
    }

    class HTMLButtonElement extends HTMLElement {}
    class HTMLAnchorElement extends HTMLElement {
        get text() {
            return this.textContent;
        }

        set text(value) {
            this.textContent = value;
        }
    }
    class HTMLAreaElement extends HTMLElement {}

    for (const element of [HTMLAnchorElement, HTMLLinkElement]) {
        Object.defineProperty(element.prototype, 'hreflang', {
            configurable: true,
            enumerable: true,
            get() {
                return this.getAttribute('hreflang') || '';
            },
            set(value) {
                this.setAttribute('hreflang', value);
            },
        });
    }

    for (const element of [HTMLAnchorElement, HTMLAreaElement, HTMLLinkElement]) {
        Object.defineProperty(element.prototype, 'relList', {
            get() {
                return (this._relTokens ??= new DOMTokenList(this, 'rel'));
            },
            set(value) {
                this.rel = String(value);
            },
        });
    }
    class DocumentFragment extends Node {
        constructor() {
            super(11, '#document-fragment');
        }

        getElementById(id) {
            return walk(this, n => !(n.nodeType === 1 && n.id === String(id)));
        }
    }
    class HTMLTemplateElement extends HTMLElement {
        constructor() {
            super('template');
            this.content = new DocumentFragment();
        }

        get shadowRootMode() {
            const value = this.getAttribute('shadowrootmode')?.toLowerCase();
            return value === 'open' || value === 'closed' ? value : '';
        }

        set shadowRootMode(value) {
            this.setAttribute('shadowrootmode', value);
        }

        get innerHTML() {
            return this.content.childNodes.map(serialize).join('');
        }

        set innerHTML(value) {
            this.content.replaceChildren();
            parseHTML(String(value), this.content, true);
        }
    }

    function reflectFlag(key, types) {
        const name = key.toLowerCase();
        const descriptor = {
            enumerable: true,
            configurable: true,
            get() {
                return this.hasAttribute(name);
            },
            set(value) {
                this.toggleAttribute(name, !!value);
            },
        };
        for (const type of types) Object.defineProperty(type.prototype, key, descriptor);
    }

    reflectFlag('disabled', [
        HTMLButtonElement,
        HTMLFieldSetElement,
        HTMLInputElement,
        HTMLLinkElement,
        HTMLOptGroupElement,
        HTMLOptionElement,
        HTMLSelectElement,
        HTMLStyleElement,
        HTMLTextAreaElement,
    ]);
    reflectFlag('multiple', [HTMLInputElement, HTMLSelectElement]);
    reflectFlag('required', [HTMLInputElement, HTMLSelectElement, HTMLTextAreaElement]);
    reflectFlag('readOnly', [HTMLInputElement, HTMLTextAreaElement]);
    reflectFlag('open', [HTMLDetailsElement, HTMLDialogElement]);
    reflectFlag('hidden', [HTMLElement]);
    for (const key of ['async', 'defer', 'noModule']) reflectFlag(key, [HTMLScriptElement]);

    const constructors = Object.assign(Object.create(null), {
        script: HTMLScriptElement,
        link: HTMLLinkElement,
        dialog: HTMLDialogElement,
        form: HTMLFormElement,
        fieldset: HTMLFieldSetElement,
        optgroup: HTMLOptGroupElement,
        details: HTMLDetailsElement,
        button: HTMLButtonElement,
        style: HTMLStyleElement,
        input: HTMLInputElement,
        div: HTMLDivElement,
        span: HTMLSpanElement,
        iframe: HTMLIFrameElement,
        label: HTMLLabelElement,
        textarea: HTMLTextAreaElement,
        select: HTMLSelectElement,
        option: HTMLOptionElement,
        img: HTMLImageElement,
        audio: HTMLAudioElement,
        video: HTMLVideoElement,
        track: HTMLTrackElement,
        canvas: HTMLCanvasElement,
        svg: SVGSVGElement,
        a: HTMLAnchorElement,
        area: HTMLAreaElement,
        template: HTMLTemplateElement,
    });

    function makeElement(tag) {
        const name = String(tag).toLowerCase(),
            type = constructors[name] || HTMLElement;
        return new type(name);
    }

    for (const cls of [
        DOMStringMap,
        HTMLMediaElement,
        SVGElement,
        SVGAElement,
        NodeList,
        HTMLCollection,
        DocumentFragment,
        ...Object.values(constructors),
    ])
        defineInterface(cls);

    const attributeName = (ns, key) =>
        ns === 'http://www.w3.org/1999/xlink' ? 'xlink:' + String(key).split(':').pop() : String(key);

    for (const target of [globalThis, Document.prototype, Element.prototype]) {
        for (const name of [
            'load',
            'error',
            'beforeinput',
            'input',
            'change',
            'click',
            'mousedown',
            'mouseup',
            'mousemove',
            'mouseover',
            'mouseout',
            'mouseenter',
            'mouseleave',
            'pointerdown',
            'pointerup',
            'pointermove',
            'pointerover',
            'pointerout',
            'pointerenter',
            'pointerleave',
            'pointercancel',
            'gotpointercapture',
            'lostpointercapture',
            'focusin',
            'focusout',
            'blur',
            'focus',
            'submit',
            'cancel',
            'close',
            'beforetoggle',
            'toggle',
            'message',
            'keydown',
            'keyup',
            'beforeunload',
            'unload',
            'pageshow',
            'pagehide',
            'wheel',
            'scroll',
            'resize',
            'visibilitychange',
        ]) {
            Object.defineProperty(target, 'on' + name, {
                value: null,
                writable: true,
                configurable: true,
            });
        }
    }

    function adjacent(target, position, child) {
        const parent = target.parentNode;
        switch (String(position).toLowerCase()) {
            case 'beforebegin':
                return parent?.insertBefore(child, target) || null;
            case 'afterend':
                return parent?.insertBefore(child, target.nextSibling) || null;
            case 'afterbegin':
                return target.insertBefore(child, target.firstChild);
            case 'beforeend':
                return target.appendChild(child);
            default:
                throw new TypeError('Unknown position');
        }
    }

    Object.assign(Element.prototype, {
        insertAdjacentElement(position, el) {
            return adjacent(this, position, el);
        },
        insertAdjacentText(position, text) {
            adjacent(this, position, new Text(text));
        },
        insertAdjacentHTML(position, html) {
            const fragment = this.ownerDocument.createDocumentFragment();
            parseHTML(String(html), fragment, true);
            adjacent(this, position, fragment);
        },
        setAttributeNS(ns, key, value) {
            this.setAttribute(attributeName(ns, key), value);
        },
        getAttributeNS(ns, key) {
            return this.getAttribute(attributeName(ns, key));
        },
        hasAttributeNS(ns, key) {
            return this.hasAttribute(attributeName(ns, key));
        },
        removeAttributeNS(ns, key) {
            this.removeAttribute(attributeName(ns, key));
        },
        getAttributeNames() {
            return Object.keys(this._attributes);
        },
        getAttributeNode(key) {
            const name = String(key).toLowerCase();
            return this.hasAttribute(name) ? attribute(this, name) : null;
        },
    });

    function attribute(el, name) {
        return {
            name,
            localName: name,
            nodeName: name,
            ownerElement: el,
            namespaceURI: null,
            get value() {
                return el.getAttribute(name);
            },
            set value(v) {
                el.setAttribute(name, v);
            },
            get nodeValue() {
                return el.getAttribute(name);
            },
            set nodeValue(v) {
                el.setAttribute(name, v ?? '');
            },
        };
    }

    Object.defineProperty(Element.prototype, 'attributes', {
        get() {
            const attrs = new NodeList();
            for (const key of this.getAttributeNames()) {
                const attr = attribute(this, key);
                attrs.push(attr);
                if (!(key in attrs) && key !== 'getNamedItem')
                    Object.defineProperty(attrs, key, { value: attr });
            }
            Object.defineProperty(attrs, 'getNamedItem', { value: key => this.getAttributeNode(key) });
            return attrs;
        },
    });
    for (const [field, selector] of [
        ['scripts', 'script'],
        ['images', 'img'],
        ['links', 'a[href]'],
        ['forms', 'form'],
    ]) {
        Object.defineProperty(Document.prototype, field, {
            configurable: true,
            get() {
                const list = liveCollection(() => this.querySelectorAll(selector));
                Object.defineProperty(this, field, { value: list, configurable: true });
                return list;
            },
        });
    }
