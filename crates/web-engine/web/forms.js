    class SubmitEvent extends Event {
        constructor(type, options = {}) {
            super(type, options);
            this.submitter = options.submitter ?? null;
        }
    }
    define('SubmitEvent', SubmitEvent);

    function submitButton(e) {
        const type = e.type.toLowerCase();
        return (
            !e.disabled &&
            ((e.localName === 'button' && (!type || type === 'submit')) ||
                (e.localName === 'input' && type === 'submit'))
        );
    }

    function submitForm(control, trusted = false) {
        const form = control.closest('form');
        if (!form) return;
        const controls = form.querySelectorAll('input,textarea,select,button');
        const submitter = submitButton(control) ? control : controls.find(submitButton);
        const event = new SubmitEvent('submit', { submitter, bubbles: true, cancelable: true });
        if (!form.dispatchEvent(event) || !trusted || page.local) return;
        const result = attempt(() => searchTarget(form, controls, submitter, control));
        port.request('FORM ' + (result || ''), 0);
    }

    function searchTarget(form, controls, submitter, control) {
        if (
            !page.forms ||
            page.noStyle ||
            !rendered(control) ||
            controls.length > 32 ||
            (
                submitter?.getAttribute('formmethod') ??
                form.getAttribute('method') ??
                'get'
            ).toLowerCase() !== 'get'
        )
            return;
        const action = submitter?.getAttribute('formaction') ?? form.getAttribute('action') ?? '';
        const url = new URL(action, page.location.href);
        if (
            url.protocol !== 'https:' ||
            url.origin !== page.location.origin ||
            url.pathname.startsWith('//')
        )
            return;
        const params = new URLSearchParams();
        let query = null;
        for (const element of controls) {
            if (element.disabled || element.form !== form) continue;
            const name = element.name;
            const type = element.type.toLowerCase();
            if (element.localName === 'button' || type === 'submit') continue;
            if (['file', 'password', 'email', 'tel'].includes(type) || element.localName === 'textarea')
                return;
            if (element.localName === 'input' && ['', 'search', 'text'].includes(type)) {
                if (
                    query ||
                    !rendered(element) ||
                    !/^(?:q|s|query|search|text|keywords?|term|search_query)$/i.test(name) ||
                    !element.value.trim()
                )
                    return;
                query = element;
                params.append(name, element.value);
            } else if (
                ['hidden', 'radio', 'checkbox'].includes(type) ||
                element.localName === 'select'
            ) {
                if ((type === 'radio' || type === 'checkbox') && !element.checked) continue;

                if (
                    /^(?:lang|language|family|go|hl|locale)$/i.test(name) &&
                    /^[a-z0-9._-]{0,32}$/i.test(element.value)
                )
                    params.append(name, element.value);
            } else if (type !== 'button' && type !== 'reset') return;
        }
        if (!query || (control !== query && control !== submitter)) return;
        const target = url.pathname + '?' + params;
        return url.origin.length + target.length <= 480 ? target : '';
    }
