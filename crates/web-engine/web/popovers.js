    const openPopovers = new Map();
    const toggling = new WeakSet();
    const toggleTasks = new WeakMap();

    class ToggleEvent extends Event {
        constructor(type, options = {}) {
            super(type, options);
            this.newState = String(options.newState ?? '');
            this.oldState = String(options.oldState ?? '');
            this.source = options.source ?? null;
        }
    }

    function popoverMode(e) {
        const mode = e.getAttribute('popover')?.toLowerCase();
        if (mode === undefined) return null;
        return mode === 'auto' || mode === '' ? 'auto' : mode === 'hint' ? 'hint' : 'manual';
    }

    function hiddenPopover(e) {
        return (
            e.hasAttribute('popover') && !openPopovers.has(e) && !(e.localName === 'dialog' && e.open)
        );
    }

    function checkPopover(e) {
        const mode = popoverMode(e);
        if (!mode) throw new DOMException('Missing popover attribute', 'NotSupportedError');
        if (!e.isConnected || (e.localName === 'dialog' && e.open))
            throw new DOMException('Popover is unavailable', 'InvalidStateError');
        return mode;
    }

    function dismissPopovers(target, mode) {
        for (const [el, item] of [...openPopovers].reverse()) {
            if (item.mode === 'manual') continue;
            if (mode === 'escape') {
                setPopover(el, false, null);
                return;
            }
            if (item.mode === 'auto' && mode === 'hint') continue;
            if (target && (el.contains(target) || item.source?.contains(target))) break;
            setPopover(el, false, null);
        }
    }

    function cleanupPopovers(changed) {
        for (const [el, item] of openPopovers) {
            if (!el.isConnected || (el === changed && popoverMode(el) !== item.mode)) {
                openPopovers.delete(el);
                topLayers.delete(el);
            }
        }
    }

    function scheduleToggle(e, options) {
        const previous = toggleTasks.get(e);
        if (previous) {
            previous.newState = options.newState;
            previous.source = options.source;
            return;
        }
        const task = { ...options, cancelable: false };
        if (
            later(
                () => {
                    toggleTasks.delete(e);
                    e.dispatchEvent(new ToggleEvent('toggle', task));
                },
                0,
                false,
                []
            )
        )
            toggleTasks.set(e, task);
    }

    function setPopover(e, show, source) {
        const mode = checkPopover(e);
        if (openPopovers.has(e) === show || toggling.has(e)) return openPopovers.has(e);
        if (source != null && !(source instanceof Element))
            throw new TypeError('Expected an Element source');
        const options = {
            source,
            oldState: show ? 'closed' : 'open',
            newState: show ? 'open' : 'closed',
            cancelable: show,
        };
        toggling.add(e);
        try {
            if (!e.dispatchEvent(new ToggleEvent('beforetoggle', options))) return false;
            if (!e.isConnected || popoverMode(e) !== mode) return false;
            if (show) {
                if (mode !== 'manual') dismissPopovers(source || e, mode);
                if (!e.isConnected || popoverMode(e) !== mode) return false;
                openPopovers.set(e, { mode, source });
                topLayers.add(e);
            } else {
                const button = openPopovers.get(e)?.source;
                openPopovers.delete(e);
                topLayers.delete(e);
                if (e.contains(document.activeElement)) focus(button?.isConnected ? button : null);
            }
            invalidateStyle();
            if (page.scripts) scheduleToggle(e, options);
        } finally {
            toggling.delete(e);
        }
        return openPopovers.has(e);
    }

    function invokePopover(el) {
        if (
            el.localName !== 'button' &&
            !(el.localName === 'input' && el.type.toLowerCase() === 'button')
        )
            return false;
        const id = el.getAttribute('popovertarget');
        if (!id) return false;
        const target = document.getElementById(id);
        if (!target || !target.hasAttribute('popover')) return false;
        const action = el.getAttribute('popovertargetaction')?.toLowerCase();
        const show = action === 'show' || (action !== 'hide' && !openPopovers.has(target));
        attempt(() => setPopover(target, show, el));
        return true;
    }

    Object.defineProperty(Element.prototype, 'popover', {
        get() {
            return popoverMode(this);
        },
        set(value) {
            if (value == null) this.removeAttribute('popover');
            else this.setAttribute('popover', value);
        },
        configurable: true,
    });
    Object.assign(Element.prototype, {
        showPopover(options = {}) {
            setPopover(this, true, options?.source ?? null);
        },
        hidePopover() {
            setPopover(this, false, null);
        },
        togglePopover(options = {}) {
            const force = typeof options === 'boolean' ? options : options?.force;
            return setPopover(
                this,
                force === undefined ? !openPopovers.has(this) : Boolean(force),
                options?.source ?? null
            );
        },
    });
    define('ToggleEvent', ToggleEvent);
