    const modalStack = [];
    const priorFocus = new WeakMap();
    const topLayers = new Set();

    function activeDialog() {
        return modalStack.at(-1);
    }

    function removeDialog(el) {
        const index = modalStack.indexOf(el);
        if (index < 0) return;
        modalStack.splice(index, 1);
        topLayers.delete(el);
        invalidateStyle();
    }

    function checkDialogs() {
        for (let i = modalStack.length - 1; i >= 0; i--) {
            const el = modalStack[i];
            if (!el.open || !el.isConnected) removeDialog(el);
        }
    }

    function openDialog(el, modal) {
        if (el.open) {
            if (modalStack.includes(el) !== modal)
                throw new DOMException('Dialog already open', 'InvalidStateError');
            return;
        }
        if (modal && (!el.isConnected || openPopovers.has(el)))
            throw new DOMException('Dialog unavailable', 'InvalidStateError');
        if (toggling.has(el)) return;
        const options = { oldState: 'closed', newState: 'open', cancelable: true };
        toggling.add(el);
        try {
            if (!el.dispatchEvent(new ToggleEvent('beforetoggle', options)) || el.open) return;
            if (modal && (!el.isConnected || openPopovers.has(el))) return;
            dismissPopovers(el, 'auto');
            if (el.open || (modal && (!el.isConnected || openPopovers.has(el)))) return;
            priorFocus.set(el, document.activeElement);
            el.open = true;
            if (modal) {
                modalStack.push(el);
                topLayers.add(el);
            }
            if (page.scripts) scheduleToggle(el, options);
            invalidateStyle();
            if (el.isConnected) {
                const controls = el
                    .querySelectorAll('button,input,textarea,select,a[href],[tabindex],[autofocus]')
                    .filter(
                        e =>
                            !e.hidden &&
                            !e.disabled &&
                            e.type !== 'hidden' &&
                            e.closest('dialog') === el
                    );
                focus(
                    el.hasAttribute('autofocus')
                        ? el
                        : controls.find(e => e.hasAttribute('autofocus')) || controls[0] || el
                );
            }
        } finally {
            toggling.delete(el);
        }
    }

    function closeDialog(el, value) {
        if (!el.open || toggling.has(el)) return;
        const options = { oldState: 'open', newState: 'closed' };
        toggling.add(el);
        try {
            el.dispatchEvent(new ToggleEvent('beforetoggle', options));
            if (!el.open) return;
            const restore = el === activeDialog() || el.contains(document.activeElement);
            const previous = priorFocus.get(el);
            priorFocus.delete(el);
            removeDialog(el);
            el.open = false;
            if (value !== undefined) el.returnValue = value;
            if (restore) focus(previous?.isConnected ? previous : activeDialog());
            invalidateStyle();
            if (page.scripts) {
                scheduleToggle(el, options);
                later(() => el.dispatchEvent(new Event('close')), 0, false, []);
            }
        } finally {
            toggling.delete(el);
        }
    }

    class HTMLDialogElement extends Element {
        get returnValue() {
            return this._returnValue ?? '';
        }

        set returnValue(value) {
            this._returnValue = String(value);
        }

        get closedBy() {
            const key = this.getAttribute('closedby')?.toLowerCase();
            return ['any', 'closerequest', 'none'].includes(key)
                ? key
                : modalStack.includes(this)
                  ? 'closerequest'
                  : 'none';
        }

        set closedBy(value) {
            this.setAttribute('closedby', value);
        }

        show() {
            openDialog(this, false);
        }

        showModal() {
            openDialog(this, true);
        }

        close(value) {
            closeDialog(this, value);
        }

        requestClose(value) {
            if (this.open && this.dispatchEvent(new Event('cancel', { cancelable: true })))
                closeDialog(this, value);
        }
    }

    function escapeLayer() {
        if ([...openPopovers.values()].some(item => item.mode !== 'manual')) {
            dismissPopovers(null, 'escape');
            return;
        }
        const dialog = activeDialog();
        if (dialog) {
            if (dialog.closedBy !== 'none') dialog.requestClose();
        } else focus(null);
    }
