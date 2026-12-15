    const constructingForms = new WeakSet();
    class FormDataEvent extends Event {
        constructor(type, options = {}) {
            if (!(options.formData instanceof FormData)) throw new TypeError('Expected form data');
            super(type, options);
            this.formData = options.formData;
        }
    }

    class FormData extends StringPairs {
        constructor(form, submitter = null) {
            super();
            if (form === undefined) return;
            if (!(form instanceof HTMLFormElement)) throw new TypeError('Expected a form');
            if (
                submitter !== null &&
                (!(submitter instanceof Element) || !submitButton(submitter) || submitter.form !== form)
            )
                throw new TypeError('Invalid submit button');
            if (constructingForms.has(form)) throw new Error('Already reading this form');
            constructingForms.add(form);
            try {
                for (const el of form.elements) {
                    const type = el.type.toLowerCase(),
                        name = el.name;
                    if (!name || el.disabled || el.closest('fieldset[disabled],datalist')) continue;
                    if (['password', 'file', 'image', 'reset', 'button'].includes(type)) continue;
                    if ((el.localName === 'button' || type === 'submit') && el !== submitter) continue;
                    if (type === 'radio' || type === 'checkbox') {
                        if (el.checked) this.append(name, el.hasAttribute('value') ? el.value : 'on');
                    } else if (el.localName === 'select' && el.multiple) {
                        for (const option of el.options)
                            if (option.hasAttribute('selected') && !option.disabled)
                                this.append(name, option.value);
                    } else this.append(name, el.value);
                }
                form.dispatchEvent(new FormDataEvent('formdata', { formData: this, bubbles: true }));
            } finally {
                constructingForms.delete(form);
            }
        }

        entry(value, filename) {
            const data = blobData.get(value);
            if (!data) {
                if (filename !== undefined) throw new TypeError('Expected a Blob');
                return String(value);
            }
            if (data.name !== undefined && filename === undefined) return value;
            return new File([value], filename === undefined ? 'blob' : filename, {
                type: data.type,
                lastModified: data.modified,
            });
        }
    }
    define('FormData', FormData);
    define('FormDataEvent', FormDataEvent);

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
        if (!form.dispatchEvent(event)) return;
        const method = submitter?.getAttribute('formmethod') ?? form.getAttribute('method');
        if (method?.toLowerCase() === 'dialog') {
            const dialog = form.closest('dialog');
            if (dialog) closeDialog(dialog, submitter?.value);
            return;
        }
        if (!trusted || page.local) return;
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
