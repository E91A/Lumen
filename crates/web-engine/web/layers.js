    function concealedOverlay(el, style) {
        const position = style.raw.position;
        return (
            (position === 'absolute' || position === 'fixed') &&
            concealed(style) &&
            !walkTree(el, child => !child._computed || concealed(child._computed), flatChildren)
        );
    }

    function foregroundPath() {
        let layer;
        for (const el of topLayers) if (rendered(el)) layer = el;
        if (layer) return [layer];
        if (!page.modal || page.modal === document.body) return [];
        const path = [];
        let fixed = 0;
        for (
            let el = page.modal;
            el && el !== document.body && path.length < LIMIT.depth;
            el = flatParent(el)
        ) {
            if (el._computed?.raw.position === 'fixed') fixed = path.length;
            path.push(el);
        }
        return path.slice(fixed);
    }

    function menuButton(element) {
        return (
            element &&
            element.getAttribute('aria-expanded') === 'true' &&
            (element.getAttribute('role') === 'combobox' ||
                ['listbox', 'menu'].includes(element.getAttribute('aria-haspopup')))
        );
    }

    function expandedMenu() {
        if (!page.scripts || topLayers.size) return null;
        let owner = focusTarget;
        if (!menuButton(owner)) {
            owner = page.menu?.owner;
            if (!menuButton(owner) && page.modal)
                owner = page.modal.querySelector('[aria-expanded="true"][aria-controls]');
        }
        if (!menuButton(owner) || !rendered(owner) || (page.modal && !page.modal.contains(owner)))
            return null;
        const id = owner.getAttribute('aria-controls');
        if (!id || id.length > 128 || /\s/.test(id)) return null;
        const content = document.getElementById(id);
        if (!content || !rendered(content) || content.contains(owner)) return null;
        for (let root = content, level = 0; root && level++ <= LIMIT.depth; root = flatParent(root)) {
            if (root === page.modal || root === document.body || root.contains(owner)) break;
            if (root._computed.raw.position === 'fixed' && root.parentElement === document.body)
                return { root, owner, content };
        }
        return null;
    }

    function insideModal(el) {
        return !page.modal || page.modal.contains(el) || !!page.menu?.content.contains(el);
    }

    function updateLayers() {
        page.modal =
            activeDialog() ??
            (page.scripts
                ? document.querySelectorAll('[aria-modal="true"]').filter(rendered).at(-1)
                : null);
        page.menu = expandedMenu();
    }
