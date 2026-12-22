"""Makes `src/wayland/protocol.rs`: the interfaces of Wayland that the window uses.

    python -I tools/wayland.py <wayland.xml> <folder of wayland-protocols>
    cargo fmt

The first is in the sources of Wayland, the second is https://gitlab.freedesktop.org/wayland/wayland-protocols.
"""
import contextlib
import pathlib
import sys
import xml.etree.ElementTree as xml

# The highest version of each interface that the window knows. An interface that another one makes has its version.
WANTED = {
    "wayland.xml": {
        "wl_callback": 1, "wl_registry": 1, "wl_compositor": 6, "wl_surface": 6, "wl_region": 1,
        "wl_subcompositor": 1, "wl_subsurface": 1, "wl_shm": 1, "wl_shm_pool": 1, "wl_buffer": 1,
        "wl_seat": 8, "wl_pointer": 8, "wl_keyboard": 8, "wl_output": 4,
        "wl_data_device_manager": 3, "wl_data_device": 3, "wl_data_source": 3, "wl_data_offer": 3,
    },
    "xdg-shell.xml": {"xdg_wm_base": 6, "xdg_surface": 6, "xdg_toplevel": 6},
    "xdg-decoration-unstable-v1.xml": {"zxdg_decoration_manager_v1": 1, "zxdg_toplevel_decoration_v1": 1},
    "viewporter.xml": {"wp_viewporter": 1, "wp_viewport": 1},
    "fractional-scale-v1.xml": {"wp_fractional_scale_manager_v1": 1, "wp_fractional_scale_v1": 1},
    "cursor-shape-v1.xml": {"wp_cursor_shape_manager_v1": 1, "wp_cursor_shape_device_v1": 1},
    "text-input-unstable-v3.xml": {"zwp_text_input_manager_v3": 1, "zwp_text_input_v3": 1},
    "xdg-activation-v1.xml": {"xdg_activation_v1": 1, "xdg_activation_token_v1": 1},
    "xdg-toplevel-icon-v1.xml": {"xdg_toplevel_icon_manager_v1": 1, "xdg_toplevel_icon_v1": 1},
    "xdg-foreign-unstable-v2.xml": {"zxdg_exporter_v2": 1, "zxdg_exported_v2": 1},
}
LETTERS = {"int": "i", "uint": "u", "fixed": "f", "string": "s", "object": "o", "new_id": "n", "array": "a", "fd": "h"}


def files(core, folder):
    found = {path.name: path for path in pathlib.Path(folder).rglob("*.xml")}
    found["wayland.xml"] = pathlib.Path(core)
    return {name: found[name] for name in WANTED}


def message(node, known):
    """The signature of a request or an event, and the interfaces of its objects."""
    since = int(node.get("since", "1"))
    signature, types = str(since) if since > 1 else "", []
    for arg in node.findall("arg"):
        if arg.get("type") == "new_id" and arg.get("interface") is None:
            # `wl_registry.bind`, which says the interface and the version in the call.
            signature, types = signature + "su", types + [None, None]
        optional = "?" if arg.get("allow-null") == "true" else ""
        signature += optional + LETTERS[arg.get("type")]
        types.append(arg.get("interface") if arg.get("interface") in known else None)
    return node.get("name"), signature, types


def camel(name):
    return "".join(part.capitalize() for part in short(name).split("_"))


def short(name):
    """The name without the prefix of its protocol and the number of its version. Both `wl` and `xdg` have a surface."""
    if name == "xdg_surface":
        return name
    parts = name.split("_")[1:]
    return "_".join(parts[:-1] if parts[-1][0] == "v" and parts[-1][1:].isdigit() else parts)


def table(messages):
    lines = []
    for name, signature, types in messages:
        if any(types):
            of = ", ".join(f"Some(&{short(t).upper()})" if t else "None" for t in types)
            lines.append(f'        with(c"{name}", c"{signature}", &[{of}]),')
        else:
            lines.append(f'        plain(c"{name}", c"{signature}"),')
    return "&[\n" + "\n".join(lines) + "\n    ]" if lines else "&[]"


def main():
    core, folder = sys.argv[1:]
    known = {name for names in WANTED.values() for name in names}
    interfaces = []
    for file, path in files(core, folder).items():
        for node in xml.parse(path).getroot().findall("interface"):
            name = node.get("name")
            if name in WANTED[file]:
                version = WANTED[file][name]
                assert version <= int(node.get("version")), name
                kept = lambda kind: [message(m, known) for m in node.findall(kind) if int(m.get("since", "1")) <= version]
                interfaces.append((name, version, kept("request"), kept("event")))
    assert {name for name, *_ in interfaces} == known
    print("//! The interfaces of Wayland that the window uses: their requests, their events and what each takes.")
    print("//! Made by `tools/wayland.py`: change that instead.")
    print("#![allow(dead_code)]\n")
    print("use crate::sys::wayland::{Interface, interface, plain, with};\n")
    print("/// Which interface an event came through.")
    print("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Kind {")
    for name, *_ in interfaces:
        print(f"    {camel(name)},")
    print("    /// One that only the tests use.\n    #[cfg(test)]\n    Test,\n}")
    for name, version, requests, events in interfaces:
        print(f"\npub static {short(name).upper()}: Interface = interface(")
        print(f'    Kind::{camel(name)},\n    c"{name}",\n    {version},')
        print(f"    {table(requests)},\n    {table(events)},\n);")
    for name, version, requests, events in interfaces:
        if requests or events:
            print(f"\npub mod {short(name)} {{")
            for kind, messages in ("", requests), ("ON_", events):
                for number, (called, *_) in enumerate(messages):
                    print(f"    pub const {kind}{called.upper()}: u32 = {number};")
            print("}")




to = pathlib.Path(__file__).parents[1] / "src/wayland/protocol.rs"
with to.open("w", encoding="utf-8", newline="\n") as out, contextlib.redirect_stdout(out):
    main()
