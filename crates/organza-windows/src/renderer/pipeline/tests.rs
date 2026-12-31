//! The bytecode in `shaders` is what the compiler makes of `shader.hlsl` and `fill.hlsl` now.
//! With `ORGANZA_WRITE_SHADERS=1` the test writes it there.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::{fs, slice};

use super::*;
use organza::scene::KIND_INSET_SHADOW;

use crate::sys::com::{Com, HResult, IUnknown, interface};

interface! {
    /// Memory that the compiler gives.
    ID3DBlob, ID3DBlobVtable: IUnknown, 0x8ba5fb08_5195_40e2_ac58_0d989c3a0102 {
        fn GetBufferPointer() -> *const c_void;
        fn GetBufferSize() -> usize;
    }
}

#[repr(C)]
struct Macro {
    name: *const c_char,
    value: *const c_char,
}

type Compile = unsafe extern "system" fn(
    source: *const c_void,
    length: usize,
    name: *const c_char,
    macros: *const Macro,
    include: *const c_void,
    entry: *const c_char,
    target: *const c_char,
    flags: u32,
    effect_flags: u32,
    code: *mut *mut ID3DBlob,
    errors: *mut *mut ID3DBlob,
) -> HResult;

type Strip =
    unsafe extern "system" fn(code: *const c_void, length: usize, flags: u32, stripped: *mut *mut ID3DBlob) -> HResult;

unsafe extern "system" {
    fn LoadLibraryA(name: *const c_char) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *const c_void;
}

const OPTIMIZE_MOST: u32 = 1 << 15;
const WARNINGS_ARE_ERRORS: u32 = 1 << 18;
/// Reflection, debug information, test blobs and private data.
const STRIP_ALL: u32 = 1 | 2 | 4 | 8;

/// The system's compiler of shaders, which no app loads.
struct Compiler {
    compile: Compile,
    strip: Strip,
}

impl Compiler {
    fn load() -> Compiler {
        // SAFETY: the library is the system's, and its two functions have these signatures.
        unsafe {
            let library = LoadLibraryA(c"d3dcompiler_47.dll".as_ptr());
            assert!(!library.is_null(), "the system has no compiler of shaders");
            let find = |name: &CStr| GetProcAddress(library, name.as_ptr());
            let (compile, strip) = (find(c"D3DCompile"), find(c"D3DStripShader"));
            assert!(!compile.is_null() && !strip.is_null());
            Compiler {
                compile: std::mem::transmute::<*const c_void, Compile>(compile),
                strip: std::mem::transmute::<*const c_void, Strip>(strip),
            }
        }
    }

    /// The bytecode of `shader`, a vertex shader or a pixel shader of `source`.
    fn code(&self, source: &str, shader: &Shader, vertex: bool) -> Vec<u8> {
        let source = source.replace("\r\n", "\n");
        let kinds = CString::new(format!("{:#x}", shader.kinds)).expect("no zero in a number");
        let one = c"1";
        let mut macros = vec![Macro { name: c"KINDS".as_ptr(), value: kinds.as_ptr() }];
        if shader.turned {
            macros.push(Macro { name: c"TURNED".as_ptr(), value: one.as_ptr() });
        }
        macros.push(Macro { name: ptr::null(), value: ptr::null() });
        let target = if vertex { c"vs_4_0" } else { c"ps_4_0" };
        let (mut code, mut errors) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: the macros end with an empty one, the texts with a zero, and what the calls write is owned here.
        unsafe {
            let answer = (self.compile)(
                source.as_ptr().cast(),
                source.len(),
                c"shader.hlsl".as_ptr(),
                macros.as_ptr(),
                ptr::null(),
                shader.entry.as_ptr(),
                target.as_ptr(),
                OPTIMIZE_MOST | WARNINGS_ARE_ERRORS,
                0,
                &mut code,
                &mut errors,
            );
            let said = Com::from_raw(errors).map(|e| String::from_utf8_lossy(bytes(&e)).into_owned());
            assert!(answer.0 >= 0, "{}: {}", shader.name, said.unwrap_or_default());
            let code = Com::from_raw(code).expect("the bytecode");
            let whole = bytes(&code);
            let stripped =
                Com::made("D3DStripShader", |out| (self.strip)(whole.as_ptr().cast(), whole.len(), STRIP_ALL, out));
            bytes(&stripped.expect("the bytecode without its notes")).to_vec()
        }
    }
}

fn bytes(blob: &Com<ID3DBlob>) -> &[u8] {
    // SAFETY: the memory is as long as the blob says and lives as long as it.
    unsafe { slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn path(shader: &Shader) -> PathBuf {
    let shaders = concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders");
    PathBuf::from(shaders).join(shader.name).with_extension("dxbc")
}

#[test]
fn the_bytecode_is_made_from_the_shader_as_it_is() {
    let compiler = Compiler::load();
    let write = std::env::var("ORGANZA_WRITE_SHADERS").is_ok_and(|v| v == "1");
    let shaders = VERTEX.iter().map(|s| (s, true)).chain(PIXEL.iter().map(|s| (s, false)));
    let shaders = shaders.chain(STEP.iter().zip([true, false])).map(|s| (include_str!("../../shader.hlsl"), s));
    let fills = FILL.iter().map(|s| (include_str!("../../fill.hlsl"), (s, true)));
    for (source, (shader, vertex)) in shaders.chain(fills) {
        let made = compiler.code(source, shader, vertex);
        if write {
            fs::write(path(shader), &made).expect("the bytecode is written");
        } else {
            let hint = "run this test with ORGANZA_WRITE_SHADERS=1 after a change of the HLSL";
            assert!(made == shader.code, "{} is not made from its HLSL: {hint}", shader.name);
        }
    }
}

#[test]
fn an_upright_call_runs_the_first_narrow_shader_with_all_its_kinds() {
    let index = |made: usize, kinds: &[u32]| shader_for(made, kinds.iter().fold(0, |all, &k| all | kind_bit(k)));
    let name = |kinds: &[u32]| PIXEL[index(PIXEL.len(), kinds)].name;
    assert_eq!(name(&[]), "text");
    assert_eq!(name(&[KIND_GLYPH, KIND_QUAD]), "text");
    assert_eq!(name(&[KIND_SHADOW]), "shadow");
    assert_eq!(name(&[KIND_ARC, KIND_GLYPH]), "line");
    assert_eq!(name(&[KIND_ARC, KIND_SHADOW]), "every");
    assert_eq!(name(&[KIND_INSET_SHADOW]), "every");
    assert_eq!(name(&[1000]), "every", "a kind that this crate does not know");
    assert_eq!(name(&[KIND_IMAGE]), "image");
    assert_eq!((PIXEL[EVERYTHING].name, PIXEL[TURNED].name), ("every", "turned"));
    assert_eq!(index(NARROW, &[KIND_QUAD]), EVERYTHING, "with no narrow shader");
}
