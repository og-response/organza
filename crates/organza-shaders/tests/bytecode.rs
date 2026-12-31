//! The bytecode for Direct3D is what the system's compiler makes of `src/hlsl` now, which `src/tests.rs` makes from
//! `src/wgsl`. With `ORGANZA_WRITE_SHADERS=1` the test writes it.
#![cfg(windows)]

use std::ffi::{CStr, c_char, c_void};
use std::path::Path;
use std::{fs, ptr, slice};

/// Memory that the compiler gives.
#[repr(C)]
struct Blob {
    calls: *const BlobCalls,
}

#[repr(C)]
struct BlobCalls {
    query: *const c_void,
    add: *const c_void,
    release: unsafe extern "system" fn(*mut Blob) -> u32,
    pointer: unsafe extern "system" fn(*mut Blob) -> *const u8,
    size: unsafe extern "system" fn(*mut Blob) -> usize,
}

type Compile = unsafe extern "system" fn(
    source: *const c_void,
    length: usize,
    name: *const c_char,
    macros: *const c_void,
    include: *const c_void,
    entry: *const c_char,
    target: *const c_char,
    flags: u32,
    effect_flags: u32,
    code: *mut *mut Blob,
    errors: *mut *mut Blob,
) -> i32;

type Strip = unsafe extern "system" fn(code: *const c_void, length: usize, flags: u32, stripped: *mut *mut Blob) -> i32;

unsafe extern "system" {
    fn LoadLibraryA(name: *const c_char) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *const c_void;
}

const OPTIMIZE_MOST: u32 = 1 << 15;
/// Reflection, debug information, test blobs and private data.
const STRIP_ALL: u32 = 1 | 2 | 4 | 8;

/// The bytes of a blob, which is gone then.
fn taken(blob: *mut Blob) -> Vec<u8> {
    if blob.is_null() {
        return Vec::new();
    }
    // SAFETY: the blob is one of the compiler's, and is not used after this.
    unsafe {
        let calls = &*(*blob).calls;
        let bytes = slice::from_raw_parts((calls.pointer)(blob), (calls.size)(blob)).to_vec();
        (calls.release)(blob);
        bytes
    }
}

fn compiler() -> (Compile, Strip) {
    // SAFETY: the library is the system's, and its two functions have these signatures.
    unsafe {
        let library = LoadLibraryA(c"d3dcompiler_47.dll".as_ptr());
        assert!(!library.is_null(), "the system has no compiler of shaders");
        let find = |name: &CStr| GetProcAddress(library, name.as_ptr());
        let (compile, strip) = (find(c"D3DCompile"), find(c"D3DStripShader"));
        assert!(!compile.is_null() && !strip.is_null());
        (std::mem::transmute::<*const c_void, Compile>(compile), std::mem::transmute::<*const c_void, Strip>(strip))
    }
}

#[test]
fn the_bytecode_is_made_from_the_hlsl_as_it_is() {
    let (compile, strip) = compiler();
    let write = std::env::var("ORGANZA_WRITE_SHADERS").is_ok_and(|v| v == "1");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for (name, fill) in organza_shaders::all().into_iter().chain([("bead", organza_shaders::bead())]) {
        let text = fs::read_to_string(source.join("hlsl").join(name).with_extension("hlsl")).unwrap();
        let text = text.replace("\r\n", "\n");
        let (mut code, mut errors, mut stripped) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: the texts end with a zero or are as long as said, and what the calls write is taken here.
        let made = unsafe {
            let answer = compile(
                text.as_ptr().cast(),
                text.len(),
                c"fill.hlsl".as_ptr(),
                ptr::null(),
                ptr::null(),
                c"fill".as_ptr(),
                c"ps_4_0".as_ptr(),
                OPTIMIZE_MOST,
                0,
                &mut code,
                &mut errors,
            );
            let said = String::from_utf8_lossy(&taken(errors)).into_owned();
            assert!(answer >= 0, "{name}: {said}");
            let whole = taken(code);
            assert!(strip(whole.as_ptr().cast(), whole.len(), STRIP_ALL, &mut stripped) >= 0);
            taken(stripped)
        };
        if write {
            fs::write(source.join("dxbc").join(name).with_extension("dxbc"), &made).expect("the bytecode is written");
        } else {
            assert!(made == fill.shader.dxbc, "{name} is not made from its HLSL: run it with ORGANZA_WRITE_SHADERS=1");
        }
    }
}
