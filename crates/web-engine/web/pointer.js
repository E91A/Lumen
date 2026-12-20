    class MouseEvent extends UIEvent {
        constructor(type, options = {}) {
            super(type, options);
            this.button = Number(options.button) || 0;
            this.buttons = Number(options.buttons) || 0;
            setModifiers(this, options);
            this.clientX = Number(options.clientX) || 0;
            this.clientY = Number(options.clientY) || 0;
            this.relatedTarget = options.relatedTarget ?? null;
        }

        getModifierState(key) {
            return modifierState(this, key);
        }

        get x() {
            return this.clientX;
        }

        get y() {
            return this.clientY;
        }

        get pageX() {
            return this.clientX + viewOffsets.x;
        }

        get pageY() {
            return this.clientY + viewOffsets.y;
        }

        get offsetX() {
            return this.clientX - (this.target?.getBoundingClientRect?.().left || 0);
        }

        get offsetY() {
            return this.clientY - (this.target?.getBoundingClientRect?.().top || 0);
        }
    }

    class PointerEvent extends MouseEvent {
        constructor(type, options = {}) {
            super(type, options);
            this.pointerId = Number(options.pointerId) || 0;
            this.pointerType = String(options.pointerType ?? '');
            this.width = Number(options.width ?? 1);
            this.height = Number(options.height ?? 1);
            this.pressure = Number(options.pressure ?? (this.buttons ? 0.5 : 0));
            this.isPrimary = !!options.isPrimary;
        }
    }

    define('MouseEvent', MouseEvent);
    define('PointerEvent', PointerEvent);

    let pressed = false;
    let captureTarget = null;

    Element.prototype.hasPointerCapture = function (id) {
        return id === 1 && captureTarget === this;
    };

    Element.prototype.setPointerCapture = function (id) {
        if (pressed && id === 1 && this.isConnected) captureTarget = this;
    };

    Element.prototype.releasePointerCapture = function (id) {
        if (id === 1 && captureTarget === this) captureTarget = null;
    };

    function pointerOptions(point) {
        return {
            ...point,
            bubbles: true,
            cancelable: true,
            composed: true,
            detail: 1,
            view: globalThis,
            pointerId: 1,
            pointerType: 'mouse',
            isPrimary: true,
        };
    }

    function pointerRoute(node) {
        const path = [];
        for (let i = 0; node && i < LIMIT.depth * 2 + 2; i++, node = flatParent(node)) path.push(node);
        return path;
    }

    function observes(node, type) {
        return handlers.get(node)?.has(type) || typeof node['on' + type] === 'function';
    }

    function crossing(route, count, point, relatedTarget, enter, pointer) {
        const prefix = pointer ? 'pointer' : 'mouse';
        const Ctor = pointer ? PointerEvent : MouseEvent;
        const type = prefix + (enter ? 'over' : 'out');
        const boundary = prefix + (enter ? 'enter' : 'leave');
        const options = { ...point, relatedTarget, button: pointer ? -1 : 0 };
        if (
            observes(globalThis, type) ||
            observes(document, type) ||
            route.some(node => observes(node, type))
        )
            route[0].dispatchEvent(new Ctor(type, options));
        options.bubbles = options.cancelable = options.composed = false;
        const captures = node =>
            handlers
                .get(node)
                ?.get(boundary)
                ?.some(entry => entry.capture);
        let watched = captures(globalThis) || captures(document) ? count : 0;
        for (let i = route.length - 1; i >= 0 && !watched; i--) if (captures(route[i])) watched = i + 1;
        for (let i = 0; i < count; i++) {
            const index = enter ? count - 1 - i : i;
            const node = route[index];
            if (node.isConnected && (index < watched || observes(node, boundary)))
                node.dispatchEvent(new Ctor(boundary, options));
        }
    }

    function movePointer(from, to, point) {
        const before = pointerRoute(from?.isConnected ? from : null);
        const after = pointerRoute(to);
        let left = before.length;
        let entered = after.length;
        while (left && entered && before[left - 1] === after[entered - 1]) {
            left--;
            entered--;
        }
        const options = { ...pointerOptions(point), detail: 0 };
        if (before.length) {
            crossing(before, left, options, to, false, true);
            crossing(before, left, options, to, false, false);
        }
        if (!to?.isConnected) return;
        const related = before[0] || null;
        crossing(after, entered, options, related, true, true);
        crossing(after, entered, options, related, true, false);
        if (!to.isConnected) return;
        to.dispatchEvent(new PointerEvent('pointermove', { ...options, button: -1 }));
        to.dispatchEvent(new MouseEvent('mousemove', options));
    }

    function pressPointer(target, point, focusControl) {
        const options = pointerOptions(point);
        const down = { ...options, buttons: 1 };
        pressed = true;
        try {
            const compatible = target.dispatchEvent(new PointerEvent('pointerdown', down));
            if (
                compatible &&
                target.isConnected &&
                target.dispatchEvent(new MouseEvent('mousedown', down)) &&
                target.isConnected &&
                !controlDisabled(target)
            )
                focusControl();
            const capture = captureTarget?.isConnected ? captureTarget : null;
            const receiver = capture || target;
            if (!receiver.isConnected) return;
            if (capture)
                capture.dispatchEvent(
                    new PointerEvent('gotpointercapture', { ...down, cancelable: false })
                );
            pressed = false;
            receiver.dispatchEvent(new PointerEvent('pointerup', options));
            if (compatible) receiver.dispatchEvent(new MouseEvent('mouseup', options));
            if (capture) {
                captureTarget = null;
                capture.dispatchEvent(
                    new PointerEvent('lostpointercapture', { ...options, cancelable: false })
                );
            }
        } finally {
            pressed = false;
            captureTarget = null;
        }
    }

    function clickEvent(point) {
        return new PointerEvent(
            'click',
            point
                ? pointerOptions(point)
                : {
                      composed: true,
                      bubbles: true,
                      cancelable: true,
                      pointerId: -1,
                      view: globalThis,
                  }
        );
    }
