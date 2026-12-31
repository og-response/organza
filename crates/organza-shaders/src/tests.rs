//! The code for each system is what the compilers make of `wgsl` now. With `ORGANZA_WRITE_SHADERS=1` the test writes it.

use std::fs;
use std::path::{Path, PathBuf};

use naga::back::{hlsl, msl, spv, wgsl};
use naga::compact::{KeepUnused, compact};
use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};
use naga::{Module, ShaderStage};

use super::{all, bead};

/// The source of the shader `name`: what all of them begin with, and its own.
fn parsed(name: &str) -> (Module, ModuleInfo) {
    let read = |name: &str| fs::read_to_string(path("wgsl", name, "wgsl")).expect("a shader").replace("\r\n", "\n");
    let source = read("fill") + "\n" + &read(name);
    let mut module =
        naga::front::wgsl::parse_str(&source).unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(&source)));
    compact(&mut module, KeepUnused::No);
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module);
    let info = info.unwrap_or_else(|err| panic!("{name}: {}", err.emit_to_string(&source)));
    (module, info)
}

fn path(dir: &str, name: &str, ending: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(dir).join(name).with_extension(ending)
}

/// Compares the file at `path` with `made`, or writes it.
fn keep(path: &Path, made: &[u8]) {
    if std::env::var("ORGANZA_WRITE_SHADERS").is_ok_and(|v| v == "1") {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, made).expect("the code is written");
        return;
    }
    let held = fs::read(path).unwrap_or_default();
    // Git may have given the text the line endings of Windows.
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).map(|text| text.replace("\r\n", "\n"));
    let same = held == made || matches!((text(&held), text(made)), (Ok(a), Ok(b)) if a == b);
    assert!(same, "{} is not made from wgsl: run this test with ORGANZA_WRITE_SHADERS=1", path.display());
}

fn spirv(module: &Module, info: &ModuleInfo) -> Vec<u8> {
    let options = spv::Options { flags: spv::WriterFlags::empty(), force_loop_bounding: false, ..Default::default() };
    let point = spv::PipelineOptions { shader_stage: ShaderStage::Fragment, entry_point: "fill".into() };
    let words = spv::write_vec(module, info, &options, Some(&point)).expect("SPIR-V");
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn metal(module: &Module, info: &ModuleInfo) -> String {
    let options = msl::Options {
        lang_version: (2, 0),
        fake_missing_bindings: true,
        zero_initialize_workgroup_memory: false,
        force_loop_bounding: false,
        ..Default::default()
    };
    msl::write_string(module, info, &options, &msl::PipelineOptions::default()).expect("Metal").0
}

fn hlsl(module: &Module, info: &ModuleInfo) -> String {
    let options =
        hlsl::Options { shader_model: hlsl::ShaderModel::V5_0, force_loop_bounding: false, ..Default::default() };
    let mut out = String::new();
    hlsl::Writer::new(&mut out, &options, &hlsl::PipelineOptions::default()).write(module, info, None).expect("HLSL");
    out
}

#[test]
fn the_code_for_each_system_is_made_from_the_wgsl_as_it_is() {
    for (name, _) in all().into_iter().chain([("bead", bead())]) {
        let (module, info) = parsed(name);
        keep(&path("spirv", name, "spv"), &spirv(&module, &info));
        keep(&path("metal", name, "metal"), metal(&module, &info).as_bytes());
        keep(&path("hlsl", name, "hlsl"), hlsl(&module, &info).as_bytes());
        let web = wgsl::write_string(&module, &info, wgsl::WriterFlags::empty()).expect("WGSL");
        keep(&path("web", name, "wgsl"), web.as_bytes());
    }
}
