    const trackRecords = new WeakMap();
    const mediaTracks = new WeakMap();
    const captionElements = new WeakMap();
    const changes = new WeakSet();
    const trackKey = {};

    class TextTrackCueList {
        constructor(key) {
            if (key !== trackKey) throw new TypeError('Illegal constructor');
            noncopyable.add(this);
        }

        get length() {
            return 0;
        }

        getCueById() {
            return null;
        }

        [Symbol.iterator]() {
            return Array.prototype.values.call(this);
        }
    }

    class TextTrack extends EventTarget {
        constructor(key, element) {
            super();
            if (key !== trackKey) throw new TypeError('Illegal constructor');
            noncopyable.add(this);
            trackRecords.set(this, { element, mode: 'disabled', state: 0 });
        }

        get kind() {
            return trackRecords.get(this).element.kind;
        }

        get label() {
            return trackRecords.get(this).element.label;
        }

        get language() {
            return trackRecords.get(this).element.srclang;
        }

        get id() {
            return trackRecords.get(this).element.id;
        }

        get inBandMetadataTrackDispatchType() {
            return '';
        }

        get mode() {
            return trackRecords.get(this).mode;
        }

        set mode(value) {
            const record = trackRecords.get(this);
            const mode = String(value);
            if (!['disabled', 'hidden', 'showing'].includes(mode) || mode === record.mode) return;
            record.mode = mode;
            const media = record.element.parentElement;
            if (!(media instanceof HTMLMediaElement)) return;
            const list = tracksFor(media);
            if (!changes.has(list)) {
                const scheduled = later(
                    () => {
                        changes.delete(list);
                        list.dispatchEvent(new Event('change'));
                    },
                    0,
                    false,
                    []
                );
                if (scheduled) changes.add(list);
            }
            if (mode === 'disabled' || record.state !== 0 || !record.element.hasAttribute('src'))
                return;
            const scheduled = later(
                () => {
                    if (record.state !== 1) return;
                    record.state = 3;
                    record.element.dispatchEvent(new Event('error'));
                },
                0,
                false,
                []
            );
            record.state = scheduled ? 1 : 3;
        }

        get cues() {
            const record = trackRecords.get(this);
            if (record.mode === 'disabled') return null;
            return (record.cues ??= new TextTrackCueList(trackKey));
        }

        get activeCues() {
            const record = trackRecords.get(this);
            if (record.mode === 'disabled') return null;
            return (record.active ??= new TextTrackCueList(trackKey));
        }
    }

    class TextTrackList extends EventTarget {
        constructor(key) {
            super();
            if (key !== trackKey) throw new TypeError('Illegal constructor');
        }

        getTrackById(id) {
            const key = String(id);
            if (key) for (const track of this) if (track.id === key) return track;
            return null;
        }

        [Symbol.iterator]() {
            return Array.prototype.values.call(this);
        }
    }

    function trackFor(element) {
        let track = captionElements.get(element);
        if (!track) {
            track = new TextTrack(trackKey, element);
            captionElements.set(element, track);
        }
        return track;
    }

    function tracksFor(media) {
        let list = mediaTracks.get(media);
        if (!list) {
            list = liveCollection(
                () => media.childNodes.filter(node => node instanceof HTMLTrackElement).map(trackFor),
                new TextTrackList(trackKey)
            );
            mediaTracks.set(media, list);
            noncopyable.add(list);
        }
        return list;
    }

    function trackState(element) {
        return trackRecords.get(captionElements.get(element))?.state ?? 0;
    }
