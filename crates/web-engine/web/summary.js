    const information = { links: [], examined: 0, seen: new Set(), index: -1, visible: false };

    function publicLabel(value, max = 90) {
        if (
            typeof value !== 'string' ||
            value.length > max ||
            /[<>\x00-\x08\x0b-\x1f\u202a-\u202e\u2066-\u2069]/.test(value)
        )
            return '';
        return clean(value).replace(/\s+/g, ' ').trim();
    }

    function addPublicLink(text, href) {
        const label = publicLabel(text);

        if (
            !label ||
            /[@=]|[a-zA-Z0-9_]{24}/.test(label) ||
            information.links.length >= 24 ||
            typeof href !== 'string' ||
            href.length > 192 ||
            href.startsWith('//') ||
            !/^(?:https:\/\/[a-z0-9.-]+)?\/[a-z0-9_./-]*$/i.test(href)
        )
            return;
        const url = attempt(() => new URL(href, page.location.href));
        if (
            !url ||
            url.protocol !== 'https:' ||
            !/^[a-z0-9.-]+\.[a-z]{2,}$/i.test(url.hostname) ||
            /[a-z0-9_-]{32}|\/(?:auth|logout|signout|token|password|session|reset)(?:\/|$)/i.test(
                url.pathname
            ) ||
            information.seen.has(url.href)
        )
            return;
        information.seen.add(url.href);
        information.links.push({ url: url.href, label });
    }

    function structuredData(el, source) {
        if (page.local || source.length > 131072 || el.hasAttribute('src') || el.closest('template'))
            return;
        const type = el.type.trim().toLowerCase();
        if (type === 'application/json') {
            if (!source.includes('"href"') || !source.includes('"text"')) return;
        } else if (type !== 'application/ld+json') return;
        information.examined += source.length;
        if (information.examined > 262144) return;
        const root = attempt(() => parseJSON(source));
        if (!root || typeof root !== 'object') return;
        let budget = 6144;

        function linkRecord(item) {
            return (
                item &&
                typeof item === 'object' &&
                typeof item.text === 'string' &&
                typeof item.href === 'string' &&
                Object.keys(item).every(
                    k => k === 'text' || k === 'href' || k === 'open_in_new_window' || k === 'target'
                )
            );
        }

        function visit(o, level) {
            if (!o || typeof o !== 'object' || level > 22 || --budget < 0) return;
            if (Array.isArray(o)) {
                if (o.length >= 2 && o.length <= 128 && o.every(linkRecord)) {
                    for (const item of o) addPublicLink(item.text, item.href);
                } else
                    for (const item of o) {
                        if (budget <= 0) break;
                        visit(item, level + 1);
                    }
            } else if (type === 'application/ld+json') {
                if (['WebPage', 'Article', 'NewsArticle', 'BlogPosting'].includes(o['@type'])) {
                    information.title ||= publicLabel(o.headline || o.name, 180);
                    information.description ||= publicLabel(o.description, 650);
                    information.body ||= publicLabel(o.articleBody, 8192);
                }
                if (o['@type'] === 'BreadcrumbList' && Array.isArray(o.itemListElement))
                    for (const item of o.itemListElement.slice(0, 20))
                        if (item?.['@type'] === 'ListItem') addPublicLink(item.name, item.item);
                if (Array.isArray(o['@graph'])) visit(o['@graph'], level + 1);
            } else {
                for (const key of Object.keys(o)) {
                    if (budget <= 0) break;
                    visit(o[key], level + 1);
                }
            }
        }

        visit(root, 0);
    }

    function readInformation(elements) {
        if (page.local) return;
        information.title = publicLabel(document.title, 180) || information.title;
        for (const el of elements) {
            if (el.localName !== 'meta' || treeRoot(el) !== document) continue;
            const key = (el.getAttribute('name') || el.getAttribute('property') || '').toLowerCase();
            const value = el.getAttribute('content');
            if (key === 'og:title') information.title ||= publicLabel(value, 180);
            if (key === 'description' || key === 'og:description')
                information.description ||= publicLabel(value, 650);
        }
    }

    function paintedArea(style) {
        if (!style.background || !(style.background >>> 24)) return false;
        const base =
            document.body?._computed?.background ||
            document.documentElement?._computed?.background ||
            0xffffffff;
        if (style.background === base && base >>> 24 === 255) return false;
        const w = unit(style.raw.width, style.font, page.width);
        const h = unit(style.raw.height, style.font, page.height);
        return (w ?? page.width) > 0 && h > 0;
    }

    function needsSummary(body, level = 0) {
        if (
            page.local ||
            (!page.scripts && !information.title && !information.links.length && !information.body)
        )
            return false;
        if (!body?._computed || level > LIMIT.depth || Number(body._computed.raw.opacity) === 0)
            return true;
        const visible = !concealed(body._computed);
        if (body.localName === 'canvas') return !visible || !canvasPicture(body);
        if (
            visible &&
            (interactive.has(body.localName) ||
                (level > 0 && paintedArea(body._computed)) ||
                pictureNodes.get(body)?.picture ||
                body._computed.raw['background-image']?.includes('url('))
        )
            return false;
        for (const n of flatChildren(body)) {
            if (
                (visible && n.nodeType === 3 && n.data.trim()) ||
                (n.nodeType === 1 && n._computed && !needsSummary(n, level + 1))
            )
                return false;
        }
        return true;
    }

    function summaryInput(type, content, mods) {
        if (!information.visible) return false;
        if (information.loading) return true;
        const total = information.links.length;
        if (type === 'BLUR') {
            information.index = -1;
            dirty();
        } else if (type === 'KEY' && content === 'Tab' && total) {
            const reverse = Number(mods) & 1;
            information.index =
                information.index < 0
                    ? reverse
                        ? total - 1
                        : 0
                    : (information.index + (reverse ? -1 : 1) + total) % total;
            dirty();
        }
        return true;
    }

    let summaryDeadline = 0;
    let summaryWaited = false;

    function waitingForPage() {
        if (!page.loaded) return true;
        if (!page.scripts) return false;
        if (!finished && loadCount) return true;
        if (!stats.ready || summaryWaited) return false;
        if (!summaryDeadline) summaryDeadline = port.now() + 1800;
        if (port.now() < summaryDeadline) return true;
        summaryWaited = true;
        summaryDeadline = 0;
        return false;
    }

    function summaryScene() {
        const dark = page.dark;
        const ink = dark ? 0xfff0f0f3 : 0xff20242a,
            secondary = dark ? 0xffb3b4ba : 0xff555d65;
        const accent = dark ? 0xff96c2f0 : 0xff295b94;
        const pad = clamp(Math.round((page.width - 620) / 2), 20, 240);
        const items = [{ parent: 0 }, { parent: 0, css: { padding: [28, pad, 32, pad] } }];

        function paragraph(value, font, color, line, space) {
            if (value)
                items.push({
                    parent: 1,
                    line,
                    css: { margin: [0, 0, space, 0] },
                    runs: [{ text: value, font, color }],
                });
        }

        information.loading = waitingForPage();
        const background = dark ? 0xff18181b : 0xfffcfcfc;
        if (information.loading) {
            information.index = -1;
            const host = publicLabel(page.location.host, 160);
            items[1].css.padding = [Math.max(20, Math.round(page.height * 0.34)), pad, 20, pad];
            items[1].align = 'center';
            paragraph('Opening ' + host + '…', 8, ink, 28, 8);
            paragraph(
                page.loaded ? 'Loading scripts and styles' : 'Loading the page',
                3,
                secondary,
                20,
                0
            );
            for (const item of items.slice(2)) item.align = 'center';
            return {
                width: page.width,
                height: page.height,
                title: 'Loading page',
                background,
                nodes: items,
            };
        }
        let heading = 'Page summary';
        let note = 'Lumen could not display the full page.';
        if (page.canRun && !page.scripts) {
            heading = 'Scripts are off';
            note =
                'This page needs JavaScript. Open Site controls and choose Run scripts to try again.';
            if (page.canLoadExternal && !page.external)
                note += ' Load external is available there too.';
        } else if (page.canLoadExternal && !page.external) {
            heading = 'External files are off';
            note =
                'Open Site controls and choose Load external to allow permitted files for this visit.';
        }
        paragraph(heading, 10, ink, 32, 8);
        paragraph(note, 5, secondary, 22, 22);
        items.push({
            parent: 1,
            background: dark ? 0xff343438 : 0xffdce0e4,
            css: { size: [null, 1], margin: [0, 0, 20, 0] },
        });
        paragraph(information.title || page.location.host, 7, ink, 24, 7);
        paragraph(information.description, 5, secondary, 22, 12);
        paragraph(information.body, 5, ink, 22, 14);
        const links = information.links;
        if (links.length) paragraph('Links from this page', 4, ink, 21, 5);
        const parent = 1;
        const start = 32768;
        for (let i = 0; i < links.length; i++) {
            const { url, label } = links[i];
            items.push({
                parent,
                node: start + i,
                url,
                line: 20,
                ring: i === information.index,
                css: { padding: [5, 0, 5, 0] },
                runs: [{ text: label, color: accent, font: 5, underline: i === information.index }],
            });
        }
        return {
            width: page.width,
            height: page.height,
            title: 'Page summary',
            background,
            editing: false,
            focus: information.index < 0 ? 0 : start + information.index,
            nodes: items,
        };
    }
