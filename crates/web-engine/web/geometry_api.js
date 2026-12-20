    function geometryInterfaces() {
        const entries = new WeakMap();

        function getMatrix(value) {
            const result = entries.get(value);
            if (!result) throw new TypeError('Expected a matrix');
            return result;
        }

        function make(type, matrix) {
            const instance = Object.create(type.prototype);
            entries.set(instance, matrix);
            return instance;
        }

        class DOMPointReadOnly {
            constructor(x = 0, y = 0, z = 0, w = 1) {
                for (const [k, v] of Object.entries({ x, y, z, w }))
                    Object.defineProperty(this, k, {
                        value: Number(v),
                        writable: new.target === DOMPoint,
                        enumerable: true,
                    });
            }

            static fromPoint({ x, y, z, w } = {}) {
                return new this(x, y, z, w);
            }

            matrixTransform(init) {
                return transformPoint(matrixFromInit(init), this);
            }

            toJSON() {
                const { x, y, z, w } = this;
                return { x, y, z, w };
            }
        }

        class DOMPoint extends DOMPointReadOnly {}

        function transformPoint(matrix, { x = 0, y = 0, z = 0, w = 1 } = {}) {
            const m = matrix.data;
            x = Number(x);
            y = Number(y);
            z = Number(z);
            w = Number(w);
            const row = i => m[i] * x + m[i + 4] * y + m[i + 8] * z + m[i + 12] * w;
            return new DOMPoint(row(0), row(1), row(2), row(3));
        }

        class DOMMatrixReadOnly {
            constructor(init = '') {
                if (typeof init === 'string') {
                    entries.set(this, parseTransform(init));
                    return;
                }
                const values = [];
                for (const value of init) {
                    if (values.length >= 16) throw new TypeError('Too many matrix entries');
                    values.push(Number(value));
                }
                entries.set(this, matrixFromList(values));
            }

            static fromMatrix(init) {
                return make(this, matrixFromInit(init));
            }

            static fromFloat32Array(array) {
                if (!(array instanceof Float32Array)) throw new TypeError('Expected a Float32Array');
                return make(this, matrixFromList(array));
            }

            static fromFloat64Array(array) {
                if (!(array instanceof Float64Array)) throw new TypeError('Expected a Float64Array');
                return make(this, matrixFromList(array));
            }

            get is2D() {
                return getMatrix(this).planar;
            }

            get isIdentity() {
                return getMatrix(this).data.every((v, i) => v === (i % 5 === 0 ? 1 : 0));
            }

            translate(x = 0, y = 0, z = 0) {
                return make(DOMMatrix, matrixProduct(getMatrix(this), matrixTranslation(x, y, z)));
            }

            scale(x = 1, y = x, z = 1, ox = 0, oy = 0, oz = 0) {
                let value = getMatrix(this);
                if (ox || oy || oz) value = matrixProduct(value, matrixTranslation(ox, oy, oz));
                value = matrixProduct(value, matrixScale(x, y, z));
                if (ox || oy || oz) value = matrixProduct(value, matrixTranslation(-ox, -oy, -oz));
                return make(DOMMatrix, value);
            }

            scale3d(scale = 1, x = 0, y = 0, z = 0) {
                return this.scale(scale, scale, scale, x, y, z);
            }

            scaleNonUniform(x = 1, y = 1) {
                return this.scale(x, y);
            }

            rotate(x = 0, y, z) {
                if (y === undefined && z === undefined) return this.rotateAxisAngle(0, 0, 1, x);
                let value = getMatrix(this);
                if (z !== undefined) value = matrixProduct(value, matrixRotation(0, 0, 1, z));
                if (y !== undefined) value = matrixProduct(value, matrixRotation(0, 1, 0, y));
                if (x) value = matrixProduct(value, matrixRotation(1, 0, 0, x));
                return make(DOMMatrix, value);
            }

            rotateAxisAngle(x = 0, y = 0, z = 0, degrees = 0) {
                return make(
                    DOMMatrix,
                    matrixProduct(getMatrix(this), matrixRotation(x, y, z, degrees))
                );
            }

            rotateFromVector(x = 0, y = 0) {
                return this.rotate((Math.atan2(y, x) * 180) / Math.PI);
            }

            skewX(angle = 0) {
                return make(DOMMatrix, matrixProduct(getMatrix(this), matrixSkew(angle, 0)));
            }

            skewY(angle = 0) {
                return make(DOMMatrix, matrixProduct(getMatrix(this), matrixSkew(0, angle)));
            }

            flipX() {
                return this.scale(-1, 1);
            }

            flipY() {
                return this.scale(1, -1);
            }

            multiply(init) {
                return make(DOMMatrix, matrixProduct(getMatrix(this), matrixFromInit(init)));
            }

            inverse() {
                return make(DOMMatrix, matrixInverse(getMatrix(this)));
            }

            transformPoint(point) {
                return transformPoint(getMatrix(this), point);
            }

            toFloat32Array() {
                return new Float32Array(getMatrix(this).data);
            }

            toFloat64Array() {
                return getMatrix(this).data.slice();
            }

            toString() {
                return matrixString(getMatrix(this));
            }

            toJSON() {
                const result = { is2D: this.is2D, isIdentity: this.isIdentity };
                for (const key of names) result[key] = this[key];
                return result;
            }
        }

        class DOMMatrix extends DOMMatrixReadOnly {
            setMatrixValue(text) {
                getMatrix(this);
                entries.set(this, parseTransform(String(text)));
                return this;
            }

            preMultiplySelf(init) {
                entries.set(this, matrixProduct(matrixFromInit(init), getMatrix(this)));
                return this;
            }

            invertSelf() {
                entries.set(this, matrixInverse(getMatrix(this)));
                return this;
            }
        }

        for (const key of [
            'translate',
            'scale',
            'scale3d',
            'rotate',
            'rotateAxisAngle',
            'rotateFromVector',
            'skewX',
            'skewY',
            'multiply',
        ]) {
            const operation = DOMMatrixReadOnly.prototype[key];
            Object.defineProperty(DOMMatrix.prototype, key + 'Self', {
                configurable: true,
                writable: true,
                value(...args) {
                    const value = operation.apply(this, args);
                    entries.set(this, getMatrix(value));
                    return this;
                },
            });
        }

        const names = [];
        for (let i = 0; i < 16; i++) {
            const key = 'm' + (1 + (i >> 2)) + (1 + (i & 3));
            const alias = affineIndices.indexOf(i);
            const property = {
                enumerable: true,
                configurable: true,
                get() {
                    return getMatrix(this).data[i];
                },
            };
            for (const name of alias === -1 ? [key] : [key, 'abcdef'[alias]]) {
                names.push(name);
                Object.defineProperty(DOMMatrixReadOnly.prototype, name, property);
                Object.defineProperty(DOMMatrix.prototype, name, {
                    ...property,
                    set(value) {
                        const matrix = getMatrix(this);
                        matrix.data[i] = value;
                        if (alias === -1 && matrix.data[i] !== (i % 5 === 0 ? 1 : 0))
                            matrix.planar = false;
                    },
                });
            }
        }

        const classes = { DOMPoint, DOMPointReadOnly, DOMMatrix, DOMMatrixReadOnly };
        for (const [name, type] of Object.entries(classes))
            Object.defineProperty(type.prototype, Symbol.toStringTag, { value: name });
        return classes;
    }
