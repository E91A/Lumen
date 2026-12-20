    const captionAPI = lazyFeature('tracks', () => ({
        Event,
        EventTarget,
        HTMLMediaElement,
        HTMLTrackElement,
        later,
        liveCollection,
        noncopyable,
    }));
    exposeFeature(captionAPI, ['TextTrack', 'TextTrackList', 'TextTrackCueList']);

    class HTMLTrackElement extends HTMLElement {
        get track() {
            return captionAPI().trackFor(this);
        }

        get readyState() {
            return captionAPI.current()?.trackState(this) ?? 0;
        }

        get kind() {
            const value = this.getAttribute('kind')?.toLowerCase() ?? 'subtitles';
            return ['subtitles', 'captions', 'descriptions', 'chapters', 'metadata'].includes(value)
                ? value
                : 'metadata';
        }

        set kind(value) {
            this.setAttribute('kind', value);
        }

        get src() {
            const value = this.getAttribute('src');
            return value == null ? '' : URL.parse(value, this.baseURI)?.href || value;
        }

        set src(value) {
            this.setAttribute('src', value);
        }

        get srclang() {
            return this.getAttribute('srclang') || '';
        }

        set srclang(value) {
            this.setAttribute('srclang', value);
        }

        get label() {
            return this.getAttribute('label') || '';
        }

        set label(value) {
            this.setAttribute('label', value);
        }

        get default() {
            return this.hasAttribute('default');
        }

        set default(value) {
            this.toggleAttribute('default', !!value);
        }
    }

    for (const [name, value] of Object.entries({ NONE: 0, LOADING: 1, LOADED: 2, ERROR: 3 })) {
        Object.defineProperty(HTMLTrackElement, name, { value, enumerable: true });
        Object.defineProperty(HTMLTrackElement.prototype, name, { value, enumerable: true });
    }
