    function walk(node, visit) {
        const stack = [...node.childNodes].reverse();
        let remaining = nodeLimit();
        while (stack.length && remaining-- > 0) {
            const n = stack.pop();
            const result = visit(n);
            if (result === false) return n;
            if (n.nodeType === 3 || n.nodeType === 8 || result === skipDescendants) continue;
            for (let i = n.childNodes.length - 1; i >= 0; --i) stack.push(n.childNodes[i]);
        }
        return null;
    }

    const noChildren = Object.freeze([]);
    class Node extends EventTarget {
        constructor(kind, name, length = Infinity) {
            super();
            const leaf = kind === 3 || kind === 8;
            if (leaf && (!page.scripts || (!page.local && !page.parsed))) {
                if (kind === 8 && length <= 16 && markerLeaves < LIMIT.markers) ++markerLeaves;
                else if (textLeaves < LIMIT.textLeaves) ++textLeaves;
            } else if (leaf && !page.local && length <= 128 && scriptLeaves < LIMIT.scriptLeaves) {
                ++scriptLeaves;
            } else if (
                NativeWeakRef &&
                page.parsed &&
                page.scripts &&
                !page.local &&
                activated &&
                transientNodes.length < 2048 &&
                lastId < idLimit()
            ) {
                transientNodes[transientNodes.length] = new NativeWeakRef(this);
            }
            if (lastId >= idLimit()) throw new RangeError('Document node limit');
            this._id = ++lastId;
            this.parentNode = null;
            if (!leaf || new.target === Node) {
                if (kind !== 1 || new.target === Node) this.nodeType = kind;
                this.nodeName = name;
                this.childNodes = [];
            }
        }

        get ownerDocument() {
            return this.nodeType === 9 ? null : nodeDocument(this);
        }

        hasChildNodes() {
            return this.childNodes.length !== 0;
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
            return elementChildren(this);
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

        get nodeValue() {
            return this.nodeType === 3 || this.nodeType === 8 ? this.data : null;
        }

        set nodeValue(value) {
            if (this.nodeType === 3 || this.nodeType === 8) this.data = value;
        }

        normalize() {
            if (this.nodeType === 3 || this.nodeType === 8) return;
            normalizeTextChildren(this);
            walk(this, node => {
                if (node.nodeType === 1) normalizeTextChildren(node);
            });
        }

        get textContent() {
            if (this.nodeType === 9) return null;
            if (this.nodeType === 3 || this.nodeType === 8) return this.data;
            let s = '';
            walk(this, n => {
                if (n.nodeType === 3) s += n.data;
            });
            return s;
        }

        set textContent(value) {
            if (this.nodeType === 9) return;
            if (this.nodeType === 3 || this.nodeType === 8) this.data = value;
            else {
                this.replaceChildren();
                if (value != null && value !== '') this.appendChild(new Text(value));
            }
        }

        isSameNode(other) {
            return this === other;
        }

        isEqualNode(other) {
            if (other == null) return false;
            if (!(other instanceof Node)) throw new TypeError('Expected node');
            if (other === this) return true;
            const pending = [this, other];
            let budget = nodeLimit();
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
                this.nodeType === 3 ||
                this.nodeType === 8 ||
                !(item instanceof Node) ||
                item.nodeType === 9 ||
                (shadowCount
                    ? shadowByRoot.has(item) || includesHost(item, this)
                    : item === this || (item.childNodes.length && item.contains(this)))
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
            const before = index ? this.childNodes[index - 1] : null;
            if (ref == null) this.childNodes.push(item);
            else this.childNodes.splice(index, 0, item);
            item.parentNode = this;
            mutation(this, 'childList', null, null, [item], noChildren, before, ref ?? null);
            return item;
        }

        appendChild(child) {
            return this.insertBefore(child, null);
        }

        removeChild(child) {
            const i = this.childNodes.indexOf(child);
            if (i < 0) throw new TypeError('Unknown child');
            const before = i ? this.childNodes[i - 1] : null,
                after = this.childNodes[i + 1] || null;
            if (liveIterators.size) removingSubtree(child);
            this.childNodes.splice(i, 1);
            child.parentNode = null;
            mutation(this, 'childList', null, null, noChildren, [child], before, after);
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
            if (this.nodeType === 3 || this.nodeType === 8) throw new TypeError('Invalid node');
            const oldChildren = this.childNodes;
            if (liveIterators.size) removingChildren(this);
            this.childNodes = [];
            for (const old of oldChildren) old.parentNode = null;
            if (oldChildren.length) mutation(this, 'childList', null, null, [], oldChildren);
            this.append(...items);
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
            const scope = this.nodeType === 9 ? this.documentElement : this;
            queryTree(this, compiled, n => {
                if (n.nodeType === 1 && matchesAny(n, compiled, scope)) list.push(n);
            });
            return list;
        }

        querySelector(selector) {
            const compiled = selectors(selector);
            const scope = this.nodeType === 9 ? this.documentElement : this;
            return queryTree(
                this,
                compiled,
                n => !(n.nodeType === 1 && matchesAny(n, compiled, scope))
            );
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
            if (this.attribute === 'class') return classesOf(this.element);
            const text = this.value;
            if (this.previous !== text) {
                this.previous = text;
                this.list = Object.freeze(
                    arrayFrom(new Set(text.split(/[\t\r\n\f ]+/).filter(Boolean)))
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
            this.value = arrayFrom(set).join(' ');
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
            this.value = arrayFrom(new Set(this.names.map(name => (name === a ? b : name)))).join(' ');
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
    const emptyAttributes = Object.freeze(Object.create(null));
    const elementNames = new Map();

    function storeAttribute(el, key, value) {
        if (el._attributes === emptyAttributes) el._attributes = Object.create(null);
        el._attributes[key] = value;
    }

    function htmlName(name) {
        let pair = elementNames.get(name);
        if (!pair) {
            pair = [name.toLowerCase(), name.toUpperCase()];
            if (name.length <= 64 && elementNames.size < 256) elementNames.set(name, pair);
        }
        return pair;
    }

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
            const names = htmlName(String(name));
            super(1, names[1]);
            if (def) definedNodes.set(this, def);
            this.localName = names[0];
            this._attributes = emptyAttributes;
        }

        get nodeType() {
            return 1;
        }

        get tagName() {
            return this.nodeName;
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
            return this._attributes[k] ?? null;
        }

        hasAttribute(k) {
            return this.getAttribute(k) !== null;
        }

        setAttribute(k, v) {
            k = String(k).toLowerCase();
            v = String(v);
            const previous = this._attributes[k] ?? null;
            if (previous !== v) {
                storeAttribute(this, k, v);
                if (k === 'class' && this._classNames) this._classNames = undefined;
                if (k === 'style') this._inline = parseInline(v);
            }
            if (k === 'nonce') {
                nonceValues.set(this, this._attributes[k]);
                if (this.isConnected) concealNonce(this);
            }
            mutation(this, 'attributes', k, previous);
        }

        removeAttribute(k) {
            k = String(k).toLowerCase();
            const previous = this._attributes[k];
            if (previous === undefined) return;
            delete this._attributes[k];
            if (k === 'class' && this._classNames) this._classNames = undefined;
            if (k === 'nonce') nonceValues.delete(this);
            if (k === 'style') delete this._inline;
            mutation(this, 'attributes', k, previous);
        }

        toggleAttribute(k, force) {
            const on = force === undefined ? !this.hasAttribute(k) : !!force;
            if (on) this.setAttribute(k, '');
            else this.removeAttribute(k);
            return on;
        }

        matches(selector) {
            return matchesAny(this, selectors(selector), this);
        }

        closest(selector) {
            if (typeof selector === 'string' && /^[a-z][a-z0-9-]*$/.test(selector)) {
                let e = this;
                for (let i = 0; e && i <= LIMIT.depth + 1; i++, e = e.parentNode)
                    if (e.localName === selector) return e;
                return null;
            }
            const compiled = selectors(selector);
            for (let e = this; e; e = e.parentElement) if (matchesAny(e, compiled, this)) return e;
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
    class HTMLElement extends Element {}

    class Document extends Node {
        constructor() {
            super(9, '#document');
            this.documentElement = this.appendChild(new HTMLElement('html'));
            this.head = this.documentElement.appendChild(new HTMLElement('head'));
            this.body = this.documentElement.appendChild(new HTMLElement('body'));
            this.readyState = 'loading';
            if (!document) focusTarget = this.body;
            this.defaultView = document ? null : globalThis;
            this.doctype = null;
        }

        get currentScript() {
            return this === document ? currentClassic : null;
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
                this.head.querySelector('title') || this.head.appendChild(new HTMLElement('title'));
            title.textContent = text;
        }

        createElement(tag) {
            const el = adoptTree(makeElement(tag), this);
            return definitions.size && this === document ? upgradeElement(el) : el;
        }

        createElementNS(ns, tag) {
            if (String(ns) === svgNamespace) return adoptTree(makeVector(tag), this);
            if (String(ns) === htmlNamespace) return this.createElement(tag);
            const el = adoptTree(new Element(tag), this);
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
            id = String(id);
            return id ? walk(this, n => !(n.nodeType === 1 && n.id === id)) : null;
        }
    }
    class HTMLDocument extends Document {}

    for (const cls of [Document, HTMLDocument, Node, Element, HTMLElement]) defineInterface(cls);
    define('window', globalThis);
    define('self', globalThis);
