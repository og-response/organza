//! The SPIR-V in `shaders` is what the compiler makes of `shader.wgsl` and `fill.wgsl` now.
//! With `ORGANZA_WRITE_SHADERS=1` the test writes it there.

use std::fs;
use std::path::PathBuf;

use naga::ShaderStage;
use naga::back::spv;
use naga::compact::{KeepUnused, compact};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use organza::scene::KIND_INSET_SHADOW;
use organza_shell::layers::kind_bit;

use super::*;

/// `shader.wgsl` for the kinds of `shader`.
fn shapes(shader: &Shader) -> String {
    let source = include_str!("../../shader.wgsl").replace("\r\n", "\n");
    let set = |kinds: u32| format!("const KINDS: u32 = {kinds:#x}u;");
    assert!(source.contains(&set(EVERY)), "the shader has the set of kinds");
    source.replace(&set(EVERY), &set(shader.kinds))
}

/// The SPIR-V of `shader`, a vertex shader or a fragment shader of `source`.
fn code(source: &str, shader: &Shader, stage: ShaderStage) -> Vec<u8> {
    let mut module =
        naga::front::wgsl::parse_str(source).unwrap_or_else(|err| panic!("{}", err.emit_to_string(source)));
    let entry = shader.entry.to_str().expect("a name in ASCII");
    module.entry_points.retain(|point| point.name == entry);
    compact(&mut module, KeepUnused::No);
    let info = Validator::new(ValidationFlags::all(), Capabilities::IMMEDIATES).validate(&module);
    let info = info.unwrap_or_else(|err| panic!("{}: {err:?}", shader.name));
    // The clip space is that of Vulkan already, and no index in the shader is out of bounds.
    let options = spv::Options {
        flags: spv::WriterFlags::empty(),
        fake_missing_bindings: true,
        force_loop_bounding: false,
        ..Default::default()
    };
    let point = spv::PipelineOptions { shader_stage: stage, entry_point: entry.into() };
    let words = spv::write_vec(&module, &info, &options, Some(&point)).expect("SPIR-V");
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn path(shader: &Shader) -> PathBuf {
    let shaders = concat!(env!("CARGO_MANIFEST_DIR"), "/src/shaders");
    PathBuf::from(shaders).join(shader.name).with_extension("spv")
}

#[test]
fn the_spirv_is_made_from_the_shader_as_it_is() {
    let write = std::env::var("ORGANZA_WRITE_SHADERS").is_ok_and(|v| v == "1");
    let vertex = VERTEX.iter().map(|s| (s, ShaderStage::Vertex));
    let fragment = FRAGMENT.iter().map(|s| (s, ShaderStage::Fragment));
    let step = STEP.iter().zip([ShaderStage::Vertex, ShaderStage::Fragment]);
    let made = vertex.chain(fragment).chain(step).map(|(s, stage)| (s, code(&shapes(s), s, stage)));
    let fill = include_str!("../../fill.wgsl").replace("\r\n", "\n");
    let fills = FILL.iter().map(|s| (s, code(&fill, s, ShaderStage::Vertex)));
    for (shader, made) in made.chain(fills) {
        if write {
            fs::write(path(shader), &made).expect("the SPIR-V is written");
        } else {
            let hint = "run this test with ORGANZA_WRITE_SHADERS=1 after a change of the WGSL";
            assert!(made == shader.code, "{} is not made from its WGSL: {hint}", shader.name);
        }
    }
}

#[test]
fn an_upright_call_runs_the_first_narrow_shader_with_all_its_kinds() {
    let index = |software: bool, kinds: &[u32]| shader_for(software, kinds.iter().fold(0, |all, &k| all | kind_bit(k)));
    let name = |kinds: &[u32]| FRAGMENT[index(true, kinds)].name;
    assert_eq!(name(&[]), "text");
    assert_eq!(name(&[KIND_GLYPH, KIND_QUAD]), "text");
    assert_eq!(name(&[KIND_SHADOW]), "shadow");
    assert_eq!(name(&[KIND_ARC, KIND_GLYPH]), "line");
    assert_eq!(name(&[KIND_ARC, KIND_SHADOW]), "every");
    assert_eq!(name(&[KIND_INSET_SHADOW]), "every");
    assert_eq!(name(&[1000]), "every", "a kind that this crate does not know");
    assert_eq!(name(&[KIND_IMAGE]), "image");
    assert_eq!((FRAGMENT[EVERYTHING].name, FRAGMENT[TURNED].name), ("every", "turned"));
    assert_eq!(index(false, &[KIND_QUAD]), EVERYTHING, "a GPU has no narrow shader");
}
