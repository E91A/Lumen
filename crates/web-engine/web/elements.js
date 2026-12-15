    class DOMStringMap {
        get [Symbol.toStringTag]() {
            return 'DOMStringMap';
        }
    }

    function datasetFor(el) {
        const name = k => 'data-' + hyphen(k);
        const present = k => typeof k === 'string' && el.hasAttribute(name(k));
        return new Proxy(new DOMStringMap(), {
            get(target, k) {
                return present(k) ? el.getAttribute(name(k)) : target[k];
            },
            set(target, k, v) {
                if (typeof k !== 'string') return Reflect.set(target, k, v);
                if (/-[a-z]/.test(k)) throw new SyntaxError('Invalid dataset key');
                el.setAttribute(name(k), v);
                return true;
            },
            has(target, k) {
                return present(k) || k in target;
            },
            ownKeys(target) {
                return [
                    ...Reflect.ownKeys(target),
                    ...Object.keys(el._attributes)
                        .filter(k => k.startsWith('data-'))
                        .map(k => camel(k.slice(5))),
                ];
            },
            deleteProperty(target, k) {
                if (!present(k)) return Reflect.deleteProperty(target, k);
                el.removeAttribute(name(k));
                return true;
            },
            getOwnPropertyDescriptor(target, k) {
                if (!present(k)) return Reflect.getOwnPropertyDescriptor(target, k);
                return {
                    configurable: true,
                    enumerable: true,
                    writable: true,
                    value: el.getAttribute(name(k)),
                };
            },
        });
    }

    class NodeList extends Array {
        item(index) {
            return this[Number(index)] || null;
        }
    }
    class HTMLCollection extends NodeList {
        namedItem(name) {
            return this.find(el => el.id === String(name) || el.name === String(name)) || null;
        }
    }

    function liveCollection(read, cache = new HTMLCollection()) {
        let version = -1;
        return new Proxy(cache, {
            get(target, key) {
                if (version !== page.version) {
                    const all = read();
                    cache.length = 0;
                    for (const item of all) cache.push(item);
                    version = page.version;
                }
                if (
                    target instanceof HTMLCollection &&
                    typeof key === 'string' &&
                    !(key in target) &&
                    !/^\d+$/.test(key)
                )
                    return target.namedItem(key) || undefined;
                return target[key];
            },
        });
    }

    class HTMLScriptElement extends Element {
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
    class HTMLStyleElement extends Element {}
    class HTMLLinkElement extends Element {}
    class HTMLFormElement extends Element {}
    class HTMLIFrameElement extends Element {
        get contentWindow() {
            return null;
        }

        get contentDocument() {
            return null;
        }
    }
    class HTMLDivElement extends Element {}
    class HTMLSpanElement extends Element {}
    class HTMLTextAreaElement extends Element {}
    class HTMLImageElement extends Element {}
    class HTMLCanvasElement extends Element {}
    class HTMLLabelElement extends Element {
        get control() {
            return labeledControl(this);
        }
    }
    class HTMLInputElement extends Element {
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
            this.nodeName = this.tagName = String(name);
        }

        get ownerSVGElement() {
            return this.parentElement?.closest('svg') || null;
        }
    }
    class SVGSVGElement extends SVGElement {}

    function makeVector(name) {
        return String(name) === 'svg' ? new SVGSVGElement(name) : new SVGElement(name);
    }

    class HTMLButtonElement extends Element {}
    class HTMLAnchorElement extends Element {}
    class HTMLAreaElement extends Element {}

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
    class Comment extends Node {
        constructor(text = '') {
            super(8, '#comment');
            this.data = String(text);
        }

        get nodeValue() {
            return this.data;
        }

        set nodeValue(text) {
            this.data = String(text);
        }
    }
    class HTMLTemplateElement extends Element {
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
    const constructors = Object.assign(Object.create(null), {
        script: HTMLScriptElement,
        link: HTMLLinkElement,
        dialog: HTMLDialogElement,
        form: HTMLFormElement,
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
        canvas: HTMLCanvasElement,
        svg: SVGSVGElement,
        a: HTMLAnchorElement,
        area: HTMLAreaElement,
        template: HTMLTemplateElement,
    });

    function makeElement(tag) {
        const name = String(tag).toLowerCase(),
            type = constructors[name] || Element;
        return new type(name);
    }

    for (const cls of [
        DOMStringMap,
        SVGElement,
        NodeList,
        HTMLCollection,
        DocumentFragment,
        Comment,
        ...Object.values(constructors),
    ])
        define(cls.name, cls);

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
                el.setAttribute(name, v);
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
