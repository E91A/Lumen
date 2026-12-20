    function requestLanguage(cookie) {
        if (
            !inActivation ||
            page.local ||
            !page.scripts ||
            page.location.protocol !== 'https:' ||
            typeof cookie !== 'string' ||
            cookie.length > 512 ||
            /[\x00-\x1f\x7f]/.test(cookie)
        )
            return;
        const assignment = cookie.split(';', 1)[0].trim();
        const match = /^(lang|language|locale|NEXT_LOCALE|i18next|g2g_regional)=([^=]+)$/.exec(
            assignment
        );
        if (!match) return;
        const name = match[1];
        let value = attempt(() => decodeURIComponent(match[2]));
        if (!value) return;
        if (name === 'g2g_regional') {
            if (!['g2g.com', 'www.g2g.com'].includes(page.location.hostname)) return;
            const region = attempt(() => parseJSON(value));
            if (
                !region ||
                region.country !== 'US' ||
                region.currency !== 'USD' ||
                typeof region.language !== 'string' ||
                Object.keys(region).length !== 3 ||
                stringify(region) !== value
            )
                return;
            value = region.language;
        }
        if (!/^[a-z]{2}(?:-[A-Z]{2})?$/.test(value)) return;
        if (port.request('LANG ' + name + ' ' + value, 0)) {
            reloadRequested = true;
            inActivation = false;
        }
    }
