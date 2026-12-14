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

    function liveCollection(read) {
        const cache = new HTMLCollection();
        let version = -1;
        return new Proxy(cache, {
            get(target, key) {
                if (version !== page.version) {
                    const all = read();
                    cache.length = 0;
                    for (const item of all) cache.push(item);
                    version = page.version;
                }
                if (typeof key === 'string' && !(key in target) && !/^\d+$/.test(key))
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
    class HTMLInputElement extends Element {}
    class HTMLButtonElement extends Element {}
    class HTMLAnchorElement extends Element {}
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
        form: HTMLFormElement,
        button: HTMLButtonElement,
        style: HTMLStyleElement,
        input: HTMLInputElement,
        a: HTMLAnchorElement,
        template: HTMLTemplateElement,
    });

    function makeElement(tag) {
        const name = String(tag).toLowerCase(),
            type = constructors[name] || Element;
        return new type(name);
    }

    for (const cls of [
        DOMStringMap,
        NodeList,
        HTMLCollection,
        DocumentFragment,
        Comment,
        ...Object.values(constructors),
    ])
        define(cls.name, cls);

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
            const fragment = new DocumentFragment();
            parseHTML(String(html), fragment, true);
            adjacent(this, position, fragment);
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
