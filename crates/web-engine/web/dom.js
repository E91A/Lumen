    function walk(node, visit) {
        const stack = [...node.childNodes].reverse();
        let count = 0;
        while (stack.length && count++ < LIMIT.nodes + textLeaves) {
            const n = stack.pop();
            if (visit(n) === false) return n;
            for (let i = n.childNodes.length - 1; i >= 0; --i) stack.push(n.childNodes[i]);
        }
        return null;
    }

    function styleProxy(el) {
        const values = el._inline ?? Object.create(null);
        const api = {
            setProperty(name, value, priority) {
                name = propertyName(name);
                values[name] = String(value) + (priority === 'important' ? ' !important' : '');
                if (el.isConnected) invalidateStyle();
            },
            removeProperty(name) {
                const previous = values[name] || '';
                delete values[name];
                if (el.isConnected) invalidateStyle();
                return previous;
            },
            getPropertyValue(name) {
                return values[name] || '';
            },
            get cssText() {
                return Object.entries(values)
                    .map(([k, v]) => k + ': ' + v)
                    .join('; ');
            },
            set cssText(s) {
                for (const k in values) delete values[k];
                for (const [k, v] of parseDeclarations(String(s))) values[k] = v;
                if (el.isConnected) invalidateStyle();
            },
        };
        el._inline = values;
        return new Proxy(api, {
            get(t, k) {
                if (typeof k !== 'string' || k in t) return t[k];
                return values[propertyName(k)] || '';
            },
            set(t, k, v) {
                if (k === 'cssText') t.cssText = v;
                else if (v == null || v === '') t.removeProperty(propertyName(k));
                else t.setProperty(k, v);
                return true;
            },
        });
    }

    const noChildren = Object.freeze([]);
    class Node extends EventTarget {
        constructor(kind, name) {
            super();
            const leaf = kind === 3 && (!page.scripts || (!page.local && !page.parsed));
            if (leaf && textLeaves < LIMIT.textLeaves) ++textLeaves;
            if (++lastId > LIMIT.nodes + textLeaves) throw new RangeError('Document node limit');
            this._id = lastId;
            this.nodeType = kind;
            this.nodeName = name;
            this.parentNode = null;
            this.childNodes = leaf && !page.scripts ? noChildren : [];
        }

        get ownerDocument() {
            return this.nodeType === 9 ? null : nodeDocument(this);
        }

        get firstChild() {
            return this.childNodes[0] || null;
        }

        get lastChild() {
            return this.childNodes.at(-1) || null;
        }

        get parentElement() {
            return this.parentNode?.nodeType === 1 ? this.parentNode : null;
        }

        get nextSibling() {
            const n = this.parentNode?.childNodes;
            return n?.[n.indexOf(this) + 1] || null;
        }

        get previousSibling() {
            const n = this.parentNode?.childNodes;
            return n?.[n.indexOf(this) - 1] || null;
        }

        get isConnected() {
            return shadowCount ? treeRoot(this, true) === document : document.contains(this);
        }

        get children() {
            return this.childNodes.filter(n => n.nodeType === 1);
        }

        get childElementCount() {
            let count = 0;
            for (const node of this.childNodes) if (node.nodeType === 1) count++;
            return count;
        }

        get firstElementChild() {
            for (const node of this.childNodes) if (node.nodeType === 1) return node;
            return null;
        }

        get lastElementChild() {
            for (let i = this.childNodes.length - 1; i >= 0; i--)
                if (this.childNodes[i].nodeType === 1) return this.childNodes[i];
            return null;
        }

        get nextElementSibling() {
            const nodes = this.parentNode?.childNodes;
            if (nodes)
                for (let i = nodes.indexOf(this) + 1; i < nodes.length; i++)
                    if (nodes[i].nodeType === 1) return nodes[i];
            return null;
        }

        get previousElementSibling() {
            const nodes = this.parentNode?.childNodes;
            if (nodes)
                for (let i = nodes.indexOf(this) - 1; i >= 0; i--)
                    if (nodes[i].nodeType === 1) return nodes[i];
            return null;
        }

        get textContent() {
            if (this.nodeType === 3) return this.data;
            let s = '';
            walk(this, n => {
                if (n.nodeType === 3) s += n.data;
            });
            return s;
        }

        set textContent(value) {
            if (this.nodeType === 3) this.data = String(value ?? '');
            else {
                this.replaceChildren();
                if (value != null && value !== '') this.appendChild(new Text(value));
            }
            dirty();
        }

        isSameNode(other) {
            return this === other;
        }

        isEqualNode(other) {
            if (other == null) return false;
            if (!(other instanceof Node)) throw new TypeError('Expected node');
            if (other === this) return true;
            const pending = [this, other];
            let budget = LIMIT.nodes + textLeaves;
            while (pending.length) {
                const b = pending.pop(),
                    a = pending.pop();
                if (a === b) continue;
                if (
                    --budget < 0 ||
                    a.nodeType !== b.nodeType ||
                    a.childNodes.length !== b.childNodes.length
                )
                    return false;
                if (a.nodeType === 1) {
                    if (
                        a.localName !== b.localName ||
                        a.namespaceURI !== b.namespaceURI ||
                        a.prefix !== b.prefix
                    )
                        return false;
                    const keys = Object.keys(a._attributes);
                    if (keys.length !== Object.keys(b._attributes).length) return false;
                    for (const k of keys) if (a._attributes[k] !== b._attributes[k]) return false;
                } else if (a.nodeName !== b.nodeName || a.data !== b.data) return false;
                if (a.childNodes.length > budget - pending.length / 2) return false;
                for (let i = a.childNodes.length - 1; i >= 0; i--)
                    pending.push(a.childNodes[i], b.childNodes[i]);
            }
            return true;
        }

        compareDocumentPosition(other) {
            if (!(other instanceof Node)) throw new TypeError('Expected node');
            if (other === this) return 0;
            const a = ancestorPath(this);
            const b = ancestorPath(other);
            if (a.at(-1) !== b.at(-1)) {
                const order =
                    a.at(-1)._id < b.at(-1)._id
                        ? Node.DOCUMENT_POSITION_FOLLOWING
                        : Node.DOCUMENT_POSITION_PRECEDING;
                return (
                    Node.DOCUMENT_POSITION_DISCONNECTED |
                    Node.DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC |
                    order
                );
            }
            let common;
            while (a.length && b.length && a.at(-1) === b.at(-1)) {
                common = a.pop();
                b.pop();
            }
            if (!a.length)
                return Node.DOCUMENT_POSITION_FOLLOWING | Node.DOCUMENT_POSITION_CONTAINED_BY;
            if (!b.length) return Node.DOCUMENT_POSITION_PRECEDING | Node.DOCUMENT_POSITION_CONTAINS;
            return common.childNodes.indexOf(a.at(-1)) < common.childNodes.indexOf(b.at(-1))
                ? Node.DOCUMENT_POSITION_FOLLOWING
                : Node.DOCUMENT_POSITION_PRECEDING;
        }

        contains(item) {
            for (let i = 0; i <= LIMIT.depth + 1 && item; i++, item = item.parentNode)
                if (item === this) return true;
            return false;
        }

        insertBefore(item, ref) {
            if (
                !(item instanceof Node) ||
                item.nodeType === 9 ||
                (shadowCount ? shadowByRoot.has(item) || includesHost(item, this) : item.contains(this))
            )
                throw new TypeError('Invalid node');
            if (item === ref) return item;
            if (item.nodeType === 11) {
                for (const child of [...item.childNodes]) this.insertBefore(child, ref);
                return item;
            }
            if (ref != null && ref.parentNode !== this) throw new TypeError('Unknown child');
            item.remove();
            if (document) adoptTree(item, nodeDocument(this));
            const index = ref == null ? this.childNodes.length : this.childNodes.indexOf(ref);
            this.childNodes.splice(index, 0, item);
            item.parentNode = this;
            mutation(this, 'childList', null, null, [item], [], item.previousSibling, item.nextSibling);
            return item;
        }

        appendChild(child) {
            return this.insertBefore(child, null);
        }

        removeChild(child) {
            const i = this.childNodes.indexOf(child);
            if (i < 0) throw new TypeError('Unknown child');
            const before = child.previousSibling,
                after = child.nextSibling;
            this.childNodes.splice(i, 1);
            child.parentNode = null;
            mutation(this, 'childList', null, null, [], [child], before, after);
            return child;
        }

        replaceChild(child, old) {
            this.insertBefore(child, old);
            return this.removeChild(old);
        }

        remove() {
            if (this.parentNode) this.parentNode.removeChild(this);
        }

        append(...items) {
            for (const n of items) this.appendChild(n instanceof Node ? n : new Text(n));
        }

        prepend(...items) {
            for (const n of items.reverse())
                this.insertBefore(n instanceof Node ? n : new Text(n), this.firstChild);
        }

        replaceChildren(...items) {
            const oldChildren = this.childNodes;
            this.childNodes = [];
            for (const old of oldChildren) old.parentNode = null;
            if (oldChildren.length) mutation(this, 'childList', null, null, [], oldChildren);
            this.append(...items);
            dirty();
        }

        before(...items) {
            for (const n of items)
                this.parentNode?.insertBefore(n instanceof Node ? n : new Text(n), this);
        }

        after(...items) {
            const next = this.nextSibling;
            for (const n of items)
                this.parentNode?.insertBefore(n instanceof Node ? n : new Text(n), next);
        }

        replaceWith(...items) {
            this.before(...items);
            this.remove();
        }

        getRootNode(options = {}) {
            return treeRoot(this, !!options?.composed);
        }

        cloneNode(deep = false) {
            return copySubtree(this, nodeDocument(this), deep);
        }

        querySelectorAll(selector) {
            const list = new NodeList();
            const compiled = selectors(selector);
            walk(this, n => {
                if (n.nodeType === 1 && matchesAny(n, compiled)) list.push(n);
            });
            return list;
        }

        querySelector(selector) {
            const compiled = selectors(selector);
            return walk(this, n => !(n.nodeType === 1 && matchesAny(n, compiled)));
        }

        getElementsByTagName(tag) {
            return liveCollection(() => this.querySelectorAll(String(tag).toLowerCase()));
        }

        getElementsByClassName(name) {
            return liveCollection(() =>
                this.querySelectorAll('.' + String(name).trim().split(/\s+/).join('.'))
            );
        }
    }
    Object.assign(Node, {
        ELEMENT_NODE: 1,
        TEXT_NODE: 3,
        DOCUMENT_NODE: 9,
        DOCUMENT_TYPE_NODE: 10,
        DOCUMENT_FRAGMENT_NODE: 11,
    });

    function ancestorPath(node) {
        const path = [];
        while (node) {
            if (path.length >= LIMIT.nodes) throw new RangeError('Cyclic node tree');
            path.push(node);
            node = node.parentNode;
        }
        return path;
    }

    for (const [key, value] of Object.entries({
        ELEMENT_NODE: 1,
        TEXT_NODE: 3,
        COMMENT_NODE: 8,
        DOCUMENT_NODE: 9,
        DOCUMENT_TYPE_NODE: 10,
        DOCUMENT_FRAGMENT_NODE: 11,
        DOCUMENT_POSITION_DISCONNECTED: 1,
        DOCUMENT_POSITION_PRECEDING: 2,
        DOCUMENT_POSITION_FOLLOWING: 4,
        DOCUMENT_POSITION_CONTAINS: 8,
        DOCUMENT_POSITION_CONTAINED_BY: 16,
        DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC: 32,
    })) {
        Object.defineProperty(Node, key, { value, enumerable: true });
        Object.defineProperty(Node.prototype, key, { value, enumerable: true });
    }

    class Text extends Node {
        constructor(value = '') {
            super(3, '#text');
            this._text = String(value);
        }

        get data() {
            return this._text;
        }

        set data(v) {
            const old = this._text;
            this._text = String(v);
            mutation(this, 'characterData', null, old);
        }

        get length() {
            return this._text.length;
        }

        appendData(v) {
            this.data += v;
        }

        get nodeValue() {
            return this.data;
        }

        set nodeValue(v) {
            this.data = String(v);
            dirty();
        }
    }

    function validToken(name) {
        const value = String(name);
        if (!value) throw new DOMException('Token is empty', 'SyntaxError');
        if (/[\t\r\n\f ]/.test(value))
            throw new DOMException('Token contains whitespace', 'InvalidCharacterError');
        return value;
    }

    class DOMTokenList {
        constructor(element, attribute) {
            this.element = element;
            this.attribute = attribute;
        }

        get names() {
            const text = this.value;
            if (this.previous !== text) {
                this.previous = text;
                this.list = Object.freeze(
                    Array.from(new Set(text.split(/[\t\r\n\f ]+/).filter(Boolean)))
                );
            }
            return this.list;
        }

        get length() {
            return this.names.length;
        }

        contains(token) {
            return this.names.includes(String(token));
        }

        get value() {
            return this.element.getAttribute(this.attribute) || '';
        }

        set value(text) {
            this.element.setAttribute(this.attribute, text);
        }

        toString() {
            return this.value;
        }

        item(index) {
            return this.names[index] ?? null;
        }

        forEach(fn, context) {
            this.names.forEach((v, i) => fn.call(context, v, i, this));
        }

        add(...names) {
            const set = new Set(this.names);
            for (const name of names) set.add(validToken(name));
            this.value = Array.from(set).join(' ');
        }

        remove(...names) {
            const drop = names.map(validToken);
            if (this.element.hasAttribute(this.attribute))
                this.value = this.names.filter(n => !drop.includes(n)).join(' ');
        }

        toggle(name, force) {
            const s = validToken(name);
            const present = this.contains(s);
            const active = force === undefined ? !present : !!force;
            if (active !== present) {
                if (active) this.add(s);
                else this.remove(s);
            }
            return active;
        }

        replace(before, after) {
            const a = validToken(before),
                b = validToken(after);
            if (!this.contains(a)) return false;
            this.value = Array.from(new Set(this.names.map(name => (name === a ? b : name)))).join(' ');
            return true;
        }

        supports(value) {
            if (this.attribute !== 'rel') throw new TypeError('This attribute has no defined tokens');
            const token = String(value).toLowerCase();
            return this.element.localName === 'link'
                ? token === 'stylesheet'
                : ['noopener', 'noreferrer'].includes(token);
        }

        entries() {
            return this.names.entries();
        }

        keys() {
            return this.names.keys();
        }

        values() {
            return this.names.values();
        }

        [Symbol.iterator]() {
            return this.values();
        }
    }

    define('DOMTokenList', DOMTokenList);

    const resolvedLinks = new WeakMap();
    class Element extends Node {
        constructor(name) {
            const def = new.target !== Element && definitionTypes.get(new.target);
            if (def) {
                if (def.frame) {
                    if (def.frame.constructed) throw new TypeError('Element already constructed');
                    def.frame.constructed = true;
                    return def.frame.element;
                }
                name = def.name;
            }
            super(1, String(name).toUpperCase());
            if (def) definedNodes.set(this, def);
            this.localName = String(name).toLowerCase();
            this.tagName = this.nodeName;
            this._attributes = Object.create(null);
        }

        get style() {
            return this._style || (this._style = styleProxy(this));
        }

        set style(text) {
            this.style.cssText = text;
        }

        get classList() {
            return this._classes || (this._classes = new DOMTokenList(this, 'class'));
        }

        get dataset() {
            return (this._dataset ??= datasetFor(this));
        }

        get namespaceURI() {
            return this._ns || 'http://www.w3.org/1999/xhtml';
        }

        get baseURI() {
            return page.location.href;
        }

        get nonce() {
            return nonceValues.get(this) ?? '';
        }

        set nonce(value) {
            nonceValues.set(this, String(value));
        }

        get innerText() {
            let text = '';
            walk(this, node => {
                if (node.nodeType === 3) text += node.data;
                else if (node.localName === 'br') text += '\n';
            });
            return text;
        }

        set innerText(value) {
            const text = String(value ?? '');
            if (!/[\r\n]/.test(text)) {
                this.textContent = text;
                return;
            }
            const fragment = new DocumentFragment();
            let start = 0;
            for (const line of text.matchAll(/\r\n?|\n/g)) {
                if (line.index > start) fragment.appendChild(new Text(text.slice(start, line.index)));
                fragment.appendChild(makeElement('br'));
                start = line.index + line[0].length;
            }
            if (start < text.length) fragment.appendChild(new Text(text.slice(start)));
            this.replaceChildren(fragment);
        }

        get innerHTML() {
            return this.childNodes.map(serialize).join('');
        }

        set innerHTML(content) {
            const fragment = this.ownerDocument.createDocumentFragment();
            parseHTML(String(content), fragment, true);
            this.replaceChildren(fragment);
        }

        get outerHTML() {
            return serialize(this);
        }

        get href() {
            const href = this.getAttribute('href');
            if (href === null) return '';
            const known = resolvedLinks.get(this);
            const base = page.location.href;
            if (known?.href === href && known.base === base) return known.value;
            const value = resolve(href, this.localName === 'link' ? LIMIT.sheetURL : 480) || '';
            resolvedLinks.set(this, { href, value, base });
            return value;
        }

        set href(s) {
            this.setAttribute('href', s);
        }

        get form() {
            return this.closest('form');
        }

        get elements() {
            return this.querySelectorAll('input,textarea,select,button');
        }

        get value() {
            if (this._value !== undefined) return this._value;
            return fieldValue(
                this,
                this.getAttribute('value') ??
                    (['textarea', 'option'].includes(this.localName) ? this.textContent : '')
            );
        }

        set value(v) {
            const next = fieldValue(this, v);
            if (this.value !== next) ranges.delete(this);
            this._value = next;
            dirtyField(this);
        }

        get selectionStart() {
            return range(this).start;
        }

        set selectionStart(n) {
            this.setSelectionRange(n, Math.max(n, this.selectionEnd));
        }

        get selectionEnd() {
            return range(this).end;
        }

        set selectionEnd(n) {
            this.setSelectionRange(this.selectionStart, n);
        }

        get selectionDirection() {
            const { caret, anchor } = range(this);
            return caret < anchor ? 'backward' : caret > anchor ? 'forward' : 'none';
        }

        set selectionDirection(direction) {
            this.setSelectionRange(this.selectionStart, this.selectionEnd, direction);
        }

        setSelectionRange(start, end, direction = 'none') {
            start = Math.min(start, end);
            if (direction === 'backward') selectRange(this, end, start);
            else selectRange(this, start, end);
        }

        select() {
            this.setSelectionRange(0, this.value.length);
        }

        get checked() {
            return this._checked ?? this.hasAttribute('checked');
        }

        set checked(v) {
            this._checked = !!v;
            if (interactions.checked) restyle(this);
            else dirty();
        }

        getAttribute(k) {
            k = String(k).toLowerCase();
            if (k === 'style' && this._style) return this.style.cssText;
            return this._attributes[k] ?? null;
        }

        hasAttribute(k) {
            return this.getAttribute(k) !== null;
        }

        setAttribute(k, v) {
            k = String(k).toLowerCase();
            const previous = this.getAttribute(k);
            this._attributes[k] = String(v);
            if (k === 'class' && this._classNames) this._classNames = undefined;
            if (k === 'nonce') {
                nonceValues.set(this, this._attributes[k]);
                if (this.isConnected) concealNonce(this);
            }
            if (k === 'style') {
                if (this._style) this._style.cssText = v;
                else {
                    this._inline = Object.create(null);
                    for (const [name, value] of parseDeclarations(String(v)))
                        this._inline[name] = value;
                }
            }
            mutation(this, 'attributes', k, previous);
        }

        removeAttribute(k) {
            k = String(k).toLowerCase();
            if (!this.hasAttribute(k)) return;
            const previous = this.getAttribute(k);
            delete this._attributes[k];
            if (k === 'class' && this._classNames) this._classNames = undefined;
            if (k === 'nonce') nonceValues.delete(this);
            if (k === 'style') {
                delete this._inline;
                delete this._style;
            }
            mutation(this, 'attributes', k, previous);
        }

        toggleAttribute(k, force) {
            const on = force === undefined ? !this.hasAttribute(k) : !!force;
            if (on) this.setAttribute(k, '');
            else this.removeAttribute(k);
            return on;
        }

        matches(selector) {
            return matchesAny(this, selectors(selector));
        }

        closest(selector) {
            if (typeof selector === 'string' && /^[a-z][a-z0-9-]*$/.test(selector)) {
                let e = this;
                for (let i = 0; e && i <= LIMIT.depth + 1; i++, e = e.parentNode)
                    if (e.localName === selector) return e;
                return null;
            }
            const compiled = selectors(selector);
            for (let e = this; e; e = e.parentElement) if (matchesAny(e, compiled)) return e;
            return null;
        }

        focus() {
            focus(this);
        }

        blur() {
            if (focusTarget === this) focus(null);
        }

        click() {
            activate(this);
        }
    }
    for (const k of [
        'id',
        'className',
        'name',
        'placeholder',
        'type',
        'title',
        'src',
        'srcset',
        'slot',
        'sizes',
        'alt',
        'htmlFor',
        'role',
        'rel',
        'as',
        'integrity',
        'media',
        'crossOrigin',
        'referrerPolicy',
        'charset',
        'target',
        'lang',
        'dir',
    ]) {
        const attr = k === 'className' ? 'class' : k === 'htmlFor' ? 'for' : k.toLowerCase();
        Object.defineProperty(Element.prototype, k, {
            get() {
                return this._attributes[attr] || '';
            },
            set(v) {
                this.setAttribute(attr, v);
            },
        });
    }
    for (const k of [
        'hidden',
        'open',
        'disabled',
        'readOnly',
        'required',
        'multiple',
        'async',
        'defer',
        'noModule',
    ]) {
        const attr = k.toLowerCase();
        Object.defineProperty(Element.prototype, k, {
            get() {
                return this._attributes[attr] !== undefined;
            },
            set(v) {
                this.toggleAttribute(k, !!v);
            },
        });
    }
    class Document extends Node {
        constructor() {
            super(9, '#document');
            this.documentElement = this.appendChild(new Element('html'));
            this.head = this.documentElement.appendChild(new Element('head'));
            this.body = this.documentElement.appendChild(new Element('body'));
            this.readyState = 'loading';
            if (!document) focusTarget = this.body;
            this.defaultView = document ? null : globalThis;
            this.doctype = null;
        }

        get activeElement() {
            return this === document ? focusInside(this) : null;
        }

        createEvent(name) {
            switch (String(name).toLowerCase()) {
                case 'event':
                case 'events':
                case 'htmlevents':
                    return new Event('');
                case 'customevent':
                    return new CustomEvent('');
                case 'mouseevent':
                case 'mouseevents':
                    return new MouseEvent('');
                case 'keyboardevent':
                    return new KeyboardEvent('');
                case 'messageevent':
                    return new MessageEvent('');
                default:
                    throw new TypeError('Unsupported event interface');
            }
        }

        get cookie() {
            return '';
        }

        set cookie(value) {}

        get referrer() {
            return '';
        }

        get domain() {
            return this === document ? page.location.hostname : '';
        }

        get URL() {
            return this === document ? page.location.href : 'about:blank';
        }

        get documentURI() {
            return this.URL;
        }

        get baseURI() {
            return this.URL;
        }

        get characterSet() {
            return 'UTF-8';
        }

        get contentType() {
            return 'text/html';
        }

        get compatMode() {
            return 'CSS1Compat';
        }

        get hidden() {
            return false;
        }

        get visibilityState() {
            return 'visible';
        }

        get location() {
            return this === document ? page.location : null;
        }

        get title() {
            return this.head.querySelector('title')?.textContent.trim() || '';
        }

        set title(text) {
            const title =
                this.head.querySelector('title') || this.head.appendChild(new Element('title'));
            title.textContent = text;
        }

        createElement(tag) {
            const el = adoptTree(makeElement(tag), this);
            return definitions.size && this === document ? upgradeElement(el) : el;
        }

        createElementNS(ns, tag) {
            if (String(ns) === svgNamespace) return adoptTree(makeVector(tag), this);
            if (String(ns) === htmlNamespace) return this.createElement(tag);
            const el = adoptTree(makeElement(tag), this);
            el._ns = String(ns);
            return el;
        }

        createComment(value) {
            return adoptTree(new Comment(value), this);
        }

        importNode(node, deep = false) {
            if (!(node instanceof Node) || node.nodeType === 9) throw new TypeError('Invalid import');
            return copySubtree(node, this, deep);
        }

        getElementsByName(name) {
            const list = new NodeList();
            walk(this, n => {
                if (n.nodeType === 1 && n.name === String(name)) list.push(n);
            });
            return list;
        }

        createTextNode(value) {
            return adoptTree(new Text(value), this);
        }

        createDocumentFragment() {
            return adoptTree(new DocumentFragment(), this);
        }

        getElementById(id) {
            return walk(this, n => !(n.nodeType === 1 && n.id === String(id)));
        }
    }
    for (const cls of [Document, Node, Text, Element]) define(cls.name, cls);
    define('HTMLDocument', Document);
    define('HTMLElement', Element);
    define('window', globalThis);
    define('self', globalThis);
