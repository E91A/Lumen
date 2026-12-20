    const affineIndices = [0, 1, 4, 5, 12, 13];

    function matrixIdentity() {
        const data = new Float64Array(16);
        data[0] = data[5] = data[10] = data[15] = 1;
        return { data, planar: true };
    }

    function matrixFromList(values) {
        const result = matrixIdentity();
        if (values.length === 16) {
            result.data.set(values);
            result.planar = false;
        } else if (values.length === 6) {
            for (let i = 0; i < 6; i++) result.data[affineIndices[i]] = values[i];
        } else throw new TypeError('Expected 6 or 16 matrix entries');
        return result;
    }

    function matrixFromInit(init) {
        const result = matrixIdentity();
        if (init == null) return result;
        for (let i = 0; i < 16; i++) {
            const alias = affineIndices.indexOf(i);
            let value = init['m' + (1 + (i >> 2)) + (1 + (i & 3))];
            if (value !== undefined) value = Number(value);
            if (alias !== -1) {
                const alternate = init['abcdef'[alias]];
                if (alternate !== undefined) {
                    const number = Number(alternate);
                    if (value !== undefined && number !== value && !(isNaN(number) && isNaN(value)))
                        throw new TypeError('Conflicting matrix entries');
                    value = number;
                }
            } else if (value !== undefined && value !== result.data[i]) result.planar = false;
            if (value !== undefined) result.data[i] = value;
        }
        const planar = init.is2D;
        if (planar && !result.planar) throw new TypeError('Expected a two-dimensional matrix');
        if (planar !== undefined) result.planar = !!planar;
        return result;
    }

    function matrixProduct(left, right) {
        const a = left.data,
            b = right.data;
        const data = new Float64Array(16);
        for (let c = 0; c < 16; c += 4) {
            for (let r = 0; r < 4; r++)
                data[c + r] =
                    a[r] * b[c] + a[4 + r] * b[c + 1] + a[8 + r] * b[c + 2] + a[12 + r] * b[c + 3];
        }
        return { data, planar: left.planar && right.planar };
    }

    function matrixInverse(source) {
        const a = source.data.slice();
        const result = matrixIdentity();
        const inverse = result.data;
        result.planar = source.planar;
        for (let c = 0; c < 4; c++) {
            let pivot = c;
            for (let r = c + 1; r < 4; r++) {
                if (Math.abs(a[c * 4 + r]) > Math.abs(a[c * 4 + pivot])) pivot = r;
            }
            const divisor = a[c * 4 + pivot];
            if (!Number.isFinite(divisor) || !divisor) {
                inverse.fill(NaN);
                result.planar = false;
                break;
            }
            for (let j = 0; j < 16; j += 4) {
                if (pivot !== c) {
                    [a[j + c], a[j + pivot]] = [a[j + pivot], a[j + c]];
                    [inverse[j + c], inverse[j + pivot]] = [inverse[j + pivot], inverse[j + c]];
                }
                a[j + c] /= divisor;
                inverse[j + c] /= divisor;
            }
            for (let r = 0; r < 4; r++) {
                if (r === c) continue;
                const factor = a[c * 4 + r];
                for (let j = 0; j < 16; j += 4) {
                    a[j + r] -= factor * a[j + c];
                    inverse[j + r] -= factor * inverse[j + c];
                }
            }
        }
        return result;
    }

    function matrixTranslation(x, y, z = 0) {
        const { data } = matrixIdentity();
        data[12] = x;
        data[13] = y;
        data[14] = z;
        return { data, planar: data[14] === 0 };
    }

    function matrixScale(x, y, z = 1) {
        const { data } = matrixIdentity();
        data[0] = x;
        data[5] = y;
        data[10] = z;
        return { data, planar: data[10] === 1 };
    }

    function matrixRotation(x, y, z, degrees) {
        const { data } = matrixIdentity();
        const length = Math.hypot(x, y, z);
        if (!length) return { data, planar: true };
        x /= length;
        y /= length;
        z /= length;
        const angle = degrees * (Math.PI / 180);
        const c = Math.cos(angle),
            s = Math.sin(angle),
            t = 1 - c;
        data[0] = c + x * x * t;
        data[1] = y * x * t + z * s;
        data[2] = z * x * t - y * s;
        data[4] = x * y * t - z * s;
        data[5] = c + y * y * t;
        data[6] = z * y * t + x * s;
        data[8] = x * z * t + y * s;
        data[9] = y * z * t - x * s;
        data[10] = c + z * z * t;
        return { data, planar: !x && !y };
    }

    function matrixSkew(x, y) {
        const result = matrixIdentity();
        result.data[4] = Math.tan(x * (Math.PI / 180));
        result.data[1] = Math.tan(y * (Math.PI / 180));
        return result;
    }

    function matrixString(matrix) {
        const { data, planar } = matrix;
        if (!data.every(Number.isFinite))
            throw new DOMException('Matrix entries must be finite', 'InvalidStateError');
        if (planar) return 'matrix(' + affineIndices.map(i => data[i]).join(', ') + ')';
        return 'matrix3d(' + data.join(', ') + ')';
    }
