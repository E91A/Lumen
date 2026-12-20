    const animations = new WeakMap();
    const animationChanges = new Set();
    const runningAnimations = new Set();
    const animationStates = new WeakMap();

    function animateStyle(effect) {
        const el = effect.target;
        if (!keyframeData.get(effect).tracks.size || !el.isConnected) return;
        animationChanges.add(el);
        let current = el;
        for (let i = 0; current && i <= LIMIT.depth; i++, current = flatParent(current))
            current._reactive = true;
        page.statesDirty = true;
        dirty();
    }

    function animationProperties(effect, raw) {
        const { progress } = effect.getComputedTiming();
        if (progress === null) return [];
        const props = [];
        for (const [name, frames] of keyframeData.get(effect).tracks)
            props.push([name, sampleTrack(name, frames, progress, raw[name])]);
        return props;
    }

    function updateAnimation(animation, state) {
        const effect = state.effect;
        if (state.status === 'running') {
            if (!runningAnimations.has(animation) && runningAnimations.size >= 24) {
                state.status = 'idle';
                throw new DOMException('Too many active animations', 'QuotaExceededError');
            }
            runningAnimations.add(animation);
            if (!effect) {
                state.due = port.now() + 1;
                return;
            }
            const { timing, endTime, tracks } = keyframeData.get(effect);
            const time = animation.currentTime;
            const distance = state.rate > 0 ? endTime - time : time;
            const interval = lastId > 1024 ? 100 : 32;
            let tick = distance / Math.abs(state.rate);
            if (tracks.size) {
                const delay = state.rate > 0 ? (timing.delay - time) / state.rate : 0;
                tick = Math.min(tick, Math.max(delay, interval));
            }
            state.due = port.now() + Math.max(1, tick);
        } else runningAnimations.delete(animation);
        if (!effect) return;
        let list = animations.get(effect.target);
        if (!list) animations.set(effect.target, (list = new Set()));

        if (
            state.status === 'idle' ||
            (state.status === 'finished' && effect.getComputedTiming().progress == null)
        ) {
            list.delete(animation);
            if (!list.size) animations.delete(effect.target);
        } else {
            if (list.size >= 8 && !list.has(animation)) {
                for (const previous of list) {
                    if (previous.playState === 'finished') list.delete(previous);
                }
            }
            if (list.size >= 8 && !list.has(animation)) {
                runningAnimations.delete(animation);
                state.status = 'idle';
                throw new DOMException('Too many effects on one element', 'QuotaExceededError');
            }
            list.add(animation);
        }
        animateStyle(effect);
    }

    function animationDeadline() {
        let due = Infinity;
        for (const animation of runningAnimations)
            due = Math.min(due, animationStates.get(animation).due);
        return due;
    }

    function runAnimations(now) {
        for (const animation of [...runningAnimations]) {
            const state = animationStates.get(animation);
            if (state.due > now || state.status !== 'running') continue;
            const end = keyframeData.get(state.effect)?.endTime ?? 0;
            const done = state.rate > 0 ? animation.currentTime >= end : animation.currentTime <= 0;
            if (done) animation.finish();
            else updateAnimation(animation, state);
        }
    }

    class Animation extends EventTarget {
        constructor(effect = null) {
            super();
            animationStates.set(this, { status: 'idle', rate: 1, position: null, effect: null });
            this.effect = effect;
            this.id = '';
            this.onfinish = null;
            this.oncancel = null;
        }

        get effect() {
            return animationStates.get(this).effect;
        }

        set effect(value) {
            const state = animationStates.get(this);
            const previous = state.effect;
            if (previous === value) return;
            const data = keyframeData.get(value);
            if (value != null && !data) throw new TypeError('Expected a KeyframeEffect');
            if (data?.owner) data.owner.effect = null;
            if (previous) {
                keyframeData.get(previous).owner = null;
                const list = animations.get(previous.target);
                list?.delete(this);
                if (!list?.size) animations.delete(previous.target);
                if (state.status !== 'idle') animateStyle(previous);
            }
            if (data) data.owner = this;
            state.effect = value ?? null;
            if (state.status !== 'idle') updateAnimation(this, state);
        }

        get playState() {
            return animationStates.get(this).status;
        }

        get pending() {
            return false;
        }

        get ready() {
            return ScriptPromise.resolve(this);
        }

        get finished() {
            const state = animationStates.get(this);
            if (!state.promise) {
                state.promise = new ScriptPromise((resolve, reject) => {
                    state.resolve = resolve;
                    state.reject = reject;
                });
                state.promise.catch(() => {});
                if (state.status === 'finished') state.resolve(this);
            }
            return state.promise;
        }

        get currentTime() {
            const state = animationStates.get(this);
            if (state.status !== 'running') return state.position;
            return state.position + (port.now() - state.start) * state.rate;
        }

        set currentTime(value) {
            const time = Number(value);
            if (!Number.isFinite(time)) throw new TypeError('Invalid animation time');
            const state = animationStates.get(this);
            if (state.status === 'idle' || state.status === 'finished') {
                if (state.status === 'finished') state.promise = null;
                state.status = 'paused';
            }
            state.position = time;
            state.start = port.now();
            updateAnimation(this, state);
        }

        get playbackRate() {
            return animationStates.get(this).rate;
        }

        set playbackRate(value) {
            if (!Number.isFinite(Number(value))) throw new TypeError('Invalid playback rate');
            const state = animationStates.get(this);
            state.position = this.currentTime;
            state.start = port.now();
            state.rate = Number(value);
            if (state.status === 'running') {
                if (!state.rate) state.status = 'paused';
                updateAnimation(this, state);
            }
        }

        play() {
            const state = animationStates.get(this);
            const end = keyframeData.get(state.effect)?.endTime ?? 0;
            const time = this.currentTime;
            const restart = time === null || (state.rate > 0 ? time >= end : time <= 0);
            state.position = restart ? (state.rate > 0 ? 0 : end) : time;
            state.start = port.now();
            if (state.status === 'finished') state.promise = null;
            state.status = state.rate ? 'running' : 'paused';
            updateAnimation(this, state);
        }

        pause() {
            const state = animationStates.get(this);
            if (state.status === 'finished') state.promise = null;
            state.position = this.currentTime ?? 0;
            state.status = 'paused';
            updateAnimation(this, state);
        }

        reverse() {
            if (!this.playbackRate) throw new DOMException('Animation stopped', 'InvalidStateError');
            this.playbackRate = -this.playbackRate;
            this.play();
        }

        finish() {
            const state = animationStates.get(this);
            if (!state.rate) throw new DOMException('Animation stopped', 'InvalidStateError');
            if (state.status === 'finished') return;
            state.position = state.rate > 0 ? (keyframeData.get(state.effect)?.endTime ?? 0) : 0;
            state.status = 'finished';
            updateAnimation(this, state);
            state.resolve?.(this);
            ScriptPromise.resolve().then(() => {
                if (this.playState === 'finished') this.dispatchEvent(new Event('finish'));
            });
        }

        cancel() {
            const state = animationStates.get(this);
            if (state.status === 'idle') return;
            state.position = null;
            state.status = 'idle';
            updateAnimation(this, state);
            state.reject?.(new DOMException('Animation canceled', 'AbortError'));
            state.promise = state.resolve = state.reject = null;
            ScriptPromise.resolve().then(() => this.dispatchEvent(new Event('cancel')));
        }

        commitStyles() {
            if (!this.effect) return;
            const target = this.effect.target;
            for (const [name, value] of animationProperties(this.effect, readStyle(target).raw))
                target.style.setProperty(name, value);
        }
    }

    Element.prototype.animate = function (frames, options) {
        const animation = new Animation(new KeyframeEffect(this, frames, options));
        animation.id = String(options?.id ?? '');
        animation.play();
        return animation;
    };

    Element.prototype.getAnimations = function (options) {
        const result = [...(animations.get(this) || [])];
        if (options?.subtree)
            walkTree(this, child => {
                const effects = animations.get(child);
                if (effects) result.push(...effects);
            });
        return result;
    };

    Document.prototype.getAnimations = function () {
        return this.documentElement.getAnimations({ subtree: true });
    };

    define('Animation', Animation);
