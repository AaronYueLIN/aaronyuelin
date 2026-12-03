let wasm;

const heap = new Array(128).fill(undefined);

heap.push(undefined, null, true, false);

let heap_next = heap.length;

function addHeapObject(obj) {
    if (heap_next === heap.length) heap.push(heap.length + 1);
    const idx = heap_next;
    heap_next = heap[idx];

    heap[idx] = obj;
    return idx;
}

function getObject(idx) { return heap[idx]; }

function dropObject(idx) {
    if (idx < 132) return;
    heap[idx] = heap_next;
    heap_next = idx;
}

function takeObject(idx) {
    const ret = getObject(idx);
    dropObject(idx);
    return ret;
}

const cachedTextDecoder = (typeof TextDecoder !== 'undefined' ? new TextDecoder('utf-8', { ignoreBOM: true, fatal: true }) : { decode: () => { throw Error('TextDecoder not available') } } );

if (typeof TextDecoder !== 'undefined') { cachedTextDecoder.decode(); };

let cachedUint8ArrayMemory0 = null;

function getUint8ArrayMemory0() {
    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
    }
    return cachedUint8ArrayMemory0;
}

function getStringFromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return cachedTextDecoder.decode(getUint8ArrayMemory0().subarray(ptr, ptr + len));
}
/**
 * @returns {Float64Array}
 */
export function constants() {
    const ret = wasm.constants();
    return takeObject(ret);
}

/**
 * @param {number} index
 * @returns {Float64Array}
 */
export function opening_rect(index) {
    const ret = wasm.opening_rect(index);
    return takeObject(ret);
}

/**
 * @param {number} px
 * @param {number} py
 * @param {number} pz
 * @param {number} ax
 * @param {number} ay
 * @param {number} az
 * @param {number} charge
 * @param {number} release
 * @returns {Float64Array}
 */
export function launch_from_aim(px, py, pz, ax, ay, az, charge, release) {
    const ret = wasm.launch_from_aim(px, py, pz, ax, ay, az, charge, release);
    return takeObject(ret);
}

let WASM_VECTOR_LEN = 0;

const cachedTextEncoder = (typeof TextEncoder !== 'undefined' ? new TextEncoder('utf-8') : { encode: () => { throw Error('TextEncoder not available') } } );

const encodeString = (typeof cachedTextEncoder.encodeInto === 'function'
    ? function (arg, view) {
    return cachedTextEncoder.encodeInto(arg, view);
}
    : function (arg, view) {
    const buf = cachedTextEncoder.encode(arg);
    view.set(buf);
    return {
        read: arg.length,
        written: buf.length
    };
});

function passStringToWasm0(arg, malloc, realloc) {

    if (realloc === undefined) {
        const buf = cachedTextEncoder.encode(arg);
        const ptr = malloc(buf.length, 1) >>> 0;
        getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
        WASM_VECTOR_LEN = buf.length;
        return ptr;
    }

    let len = arg.length;
    let ptr = malloc(len, 1) >>> 0;

    const mem = getUint8ArrayMemory0();

    let offset = 0;

    for (; offset < len; offset++) {
        const code = arg.charCodeAt(offset);
        if (code > 0x7F) break;
        mem[ptr + offset] = code;
    }

    if (offset !== len) {
        if (offset !== 0) {
            arg = arg.slice(offset);
        }
        ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
        const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
        const ret = encodeString(arg, view);

        offset += ret.written;
        ptr = realloc(ptr, len, offset, 1) >>> 0;
    }

    WASM_VECTOR_LEN = offset;
    return ptr;
}
/**
 * @param {string} spec_json
 * @returns {number}
 */
export function xg_start(spec_json) {
    const ptr0 = passStringToWasm0(spec_json, wasm.__wbindgen_export_0, wasm.__wbindgen_export_1);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.xg_start(ptr0, len0);
    return ret >>> 0;
}

/**
 * @param {number} chunk
 * @returns {Float64Array}
 */
export function xg_poll(chunk) {
    const ret = wasm.xg_poll(chunk);
    return takeObject(ret);
}

/**
 * @param {number} id
 */
export function xg_cancel(id) {
    wasm.xg_cancel(id);
}

export function xg_dispose() {
    wasm.xg_dispose();
}

/**
 * Runs the whole job on the isolated workspace world. `xg_cancel` is
 * observed between chunks when this call's progress hook is not used;
 * the worker should `xg_poll` so the event loop can deliver cancel.
 * @param {string} spec_json
 * @returns {Float64Array}
 */
export function xg_run(spec_json) {
    const ptr0 = passStringToWasm0(spec_json, wasm.__wbindgen_export_0, wasm.__wbindgen_export_1);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.xg_run(ptr0, len0);
    return takeObject(ret);
}

const WasmWorldFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_wasmworld_free(ptr >>> 0, 1));

export class WasmWorld {

    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        WasmWorldFinalization.unregister(this);
        return ptr;
    }

    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_wasmworld_free(ptr, 0);
    }
    release_hand() {
        wasm.wasmworld_release_hand(this.__wbg_ptr);
    }
    constructor() {
        const ret = wasm.wasmworld_new();
        this.__wbg_ptr = ret >>> 0;
        WasmWorldFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * @returns {Float64Array}
     */
    book() {
        const ret = wasm.wasmworld_book(this.__wbg_ptr);
        return takeObject(ret);
    }
    /**
     * @param {number} x
     * @param {number} z
     */
    drag(x, z) {
        wasm.wasmworld_drag(this.__wbg_ptr, x, z);
    }
    /**
     * @param {number} x
     * @param {number} z
     */
    hold(x, z) {
        wasm.wasmworld_hold(this.__wbg_ptr, x, z);
    }
    /**
     * @returns {Float64Array}
     */
    pose() {
        const ret = wasm.wasmworld_pose(this.__wbg_ptr);
        return takeObject(ret);
    }
    /**
     * @param {number} dt
     * @returns {Float64Array}
     */
    step(dt) {
        const ret = wasm.wasmworld_step(this.__wbg_ptr, dt);
        return takeObject(ret);
    }
    /**
     * @returns {number}
     */
    time() {
        const ret = wasm.wasmworld_time(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {boolean}
     */
    awake() {
        const ret = wasm.wasmworld_awake(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * Live `physics-rapier.js` `place` is `hold` and does not apply `y`.
     * @param {number} x
     * @param {number} y
     * @param {number} z
     */
    place(x, y, z) {
        wasm.wasmworld_place(this.__wbg_ptr, x, y, z);
    }
    /**
     * @param {number} x
     * @param {number} z
     */
    reset(x, z) {
        wasm.wasmworld_reset(this.__wbg_ptr, x, z);
    }
    /**
     * @param {number} vx
     * @param {number} vy
     * @param {number} vz
     */
    launch(vx, vy, vz) {
        wasm.wasmworld_launch(this.__wbg_ptr, vx, vy, vz);
    }
    /**
     * @returns {number}
     */
    shot_id() {
        const ret = wasm.wasmworld_shot_id(this.__wbg_ptr);
        return ret >>> 0;
    }
    let_roll() {
        wasm.wasmworld_let_roll(this.__wbg_ptr);
    }
}

async function __wbg_load(module, imports) {
    if (typeof Response === 'function' && module instanceof Response) {
        if (typeof WebAssembly.instantiateStreaming === 'function') {
            try {
                return await WebAssembly.instantiateStreaming(module, imports);

            } catch (e) {
                if (module.headers.get('Content-Type') != 'application/wasm') {
                    console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                } else {
                    throw e;
                }
            }
        }

        const bytes = await module.arrayBuffer();
        return await WebAssembly.instantiate(bytes, imports);

    } else {
        const instance = await WebAssembly.instantiate(module, imports);

        if (instance instanceof WebAssembly.Instance) {
            return { instance, module };

        } else {
            return instance;
        }
    }
}

function __wbg_get_imports() {
    const imports = {};
    imports.wbg = {};
    imports.wbg.__wbg_newwithlength_5ebc38e611488614 = function(arg0) {
        const ret = new Float64Array(arg0 >>> 0);
        return addHeapObject(ret);
    };
    imports.wbg.__wbg_setindex_1ee8d4cff9651c00 = function(arg0, arg1, arg2) {
        getObject(arg0)[arg1 >>> 0] = arg2;
    };
    imports.wbg.__wbindgen_object_clone_ref = function(arg0) {
        const ret = getObject(arg0);
        return addHeapObject(ret);
    };
    imports.wbg.__wbindgen_object_drop_ref = function(arg0) {
        takeObject(arg0);
    };
    imports.wbg.__wbindgen_throw = function(arg0, arg1) {
        throw new Error(getStringFromWasm0(arg0, arg1));
    };

    return imports;
}

function __wbg_init_memory(imports, memory) {

}

function __wbg_finalize_init(instance, module) {
    wasm = instance.exports;
    __wbg_init.__wbindgen_wasm_module = module;
    cachedUint8ArrayMemory0 = null;



    return wasm;
}

function initSync(module) {
    if (wasm !== undefined) return wasm;


    if (typeof module !== 'undefined') {
        if (Object.getPrototypeOf(module) === Object.prototype) {
            ({module} = module)
        } else {
            console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
        }
    }

    const imports = __wbg_get_imports();

    __wbg_init_memory(imports);

    if (!(module instanceof WebAssembly.Module)) {
        module = new WebAssembly.Module(module);
    }

    const instance = new WebAssembly.Instance(module, imports);

    return __wbg_finalize_init(instance, module);
}

async function __wbg_init(module_or_path) {
    if (wasm !== undefined) return wasm;


    if (typeof module_or_path !== 'undefined') {
        if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
            ({module_or_path} = module_or_path)
        } else {
            console.warn('using deprecated parameters for the initialization function; pass a single object instead')
        }
    }

    if (typeof module_or_path === 'undefined') {
        module_or_path = new URL('aaronyuelin_wasm_bg.wasm', import.meta.url);
    }
    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }

    __wbg_init_memory(imports);

    const { instance, module } = await __wbg_load(await module_or_path, imports);

    return __wbg_finalize_init(instance, module);
}

export { initSync };
export default __wbg_init;
