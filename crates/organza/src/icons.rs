//! The icons Organza ships, drawn for this repo as SVG strings with a 24 by 24
//! view box. Together they use every path command, both fill rules, strokes
//! and fills, and the circle, ellipse, rect, line, polyline and polygon
//! elements. [`ALL`] lists them as (name, svg).

/// A check mark.
pub const CHECK: &str =
    r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2.5" d="M4 12.5l5 5L20 6"/></svg>"#;
/// A cross, as on a close button.
pub const CLOSE: &str =
    r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2.5" d="M6 6L18 18M18 6L6 18"/></svg>"#;
/// A plus sign.
pub const PLUS: &str =
    r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2.5" d="M12 5V19M5 12H19"/></svg>"#;
/// A chevron pointing down.
pub const CHEVRON_DOWN: &str =
    r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2.5" d="M6 9l6 6 6-6"/></svg>"#;
/// An arrow pointing right.
pub const ARROW_RIGHT: &str =
    r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M5 12h14M13 6l6 6-6 6"/></svg>"#;
/// A heart.
pub const HEART: &str = r#"<svg viewBox="0 0 24 24"><path d="M12 20.5C4 15 2.5 11 2.5 8a5 5 0 0 1 9.5-2.5 5 5 0 0 1 9.5 2.5S20 15 12 20.5z"/></svg>"#;
/// A five-point star.
pub const STAR: &str = r#"<svg viewBox="0 0 24 24"><polygon points="12,3 14.8,9 21,9.5 16.2,13.8 17.7,20 12,16.6 6.3,20 7.8,13.8 3,9.5 9.2,9"/></svg>"#;
/// An information sign: a circle with an i.
pub const INFO: &str = r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="none" stroke="black" stroke-width="2"/><circle cx="12" cy="7.5" r="1.25"/><line fill="none" stroke="black" stroke-width="2" x1="12" y1="11" x2="12" y2="17"/></svg>"#;
/// An open eye.
pub const EYE: &str = r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M2 12Q7 4 12 4T22 12q-5 8-10 8t-10-8Z"/><circle cx="12" cy="12" r="3"/></svg>"#;
/// A magnifying glass.
pub const SEARCH: &str = r#"<svg viewBox="0 0 24 24"><circle cx="10.5" cy="10.5" r="6.5" fill="none" stroke="black" stroke-width="2.2"/><path fill="none" stroke="black" stroke-width="2.2" d="M15.5 15.5L21 21"/></svg>"#;
/// A padlock.
pub const LOCK: &str = r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M6 10h12a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM12 13.5a1.5 1.5 0 1 0 0 3a1.5 1.5 0 1 0 0-3z"/><path fill="none" stroke="black" stroke-width="2" d="M8 10V7.5A4 4 0 0 1 16 7.5V10"/></svg>"#;
/// A lightning bolt.
pub const BOLT: &str = r#"<svg viewBox="0 0 24 24"><path d="M13 2L4 14h7l-1 8 9-12h-7z"/></svg>"#;
/// A clock face.
pub const CLOCK: &str = r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="none" stroke="black" stroke-width="2"/><path fill="none" stroke="black" stroke-width="2" d="M12 7v5l3.5 2"/></svg>"#;
/// A folder.
pub const FOLDER: &str = r#"<svg viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>"#;
/// Wi-Fi signal arcs.
pub const WIFI: &str = r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M2 9A14 14 0 0 1 22 9M5 12.5A9.5 9.5 0 0 1 19 12.5M8.5 16A5 5 0 0 1 15.5 16"/><circle cx="12" cy="19.5" r="1.5"/></svg>"#;
/// A person's head and shoulders.
pub const USER: &str = r#"<svg viewBox="0 0 24 24"><ellipse cx="12" cy="8" rx="4" ry="4.5"/><path d="M4 21c0-4.4 3.6-7 8-7s8 2.6 8 7z"/></svg>"#;
/// A download arrow above a tray.
pub const DOWNLOAD: &str = r#"<svg viewBox="0 0 24 24"><polyline fill="none" stroke="black" stroke-width="2" points="6 14 12 20 18 14"/><line fill="none" stroke="black" stroke-width="2" x1="12" y1="3" x2="12" y2="19"/></svg>"#;
/// A warning triangle with an exclamation mark.
pub const WARNING: &str =
    r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M12 2.5L22.5 21h-21zM11 9h2v6h-2zm0 7.5h2v2h-2z"/></svg>"#;
/// An envelope.
pub const MAIL: &str = r#"<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2" fill="none" stroke="black" stroke-width="2"/><polyline fill="none" stroke="black" stroke-width="2" points="3 7 12 13 21 7"/></svg>"#;
/// A four-point sparkle.
pub const SPARKLE: &str = r#"<svg viewBox="0 0 24 24"><path d="M12 2Q13.5 10.5 22 12Q13.5 13.5 12 22Q10.5 13.5 2 12Q10.5 10.5 12 2Z"/></svg>"#;

/// Every icon, as (name, svg).
pub const ALL: &[(&str, &str)] = &[
    ("check", CHECK),
    ("close", CLOSE),
    ("plus", PLUS),
    ("chevron-down", CHEVRON_DOWN),
    ("arrow-right", ARROW_RIGHT),
    ("heart", HEART),
    ("star", STAR),
    ("info", INFO),
    ("eye", EYE),
    ("search", SEARCH),
    ("lock", LOCK),
    ("bolt", BOLT),
    ("clock", CLOCK),
    ("folder", FOLDER),
    ("wifi", WIFI),
    ("user", USER),
    ("download", DOWNLOAD),
    ("warning", WARNING),
    ("mail", MAIL),
    ("sparkle", SPARKLE),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon::Icon;

    /// The text of every `d` attribute in the set.
    fn path_data() -> String {
        ALL.iter()
            .flat_map(|(_, svg)| svg.split("d=\"").skip(1).map(|rest| rest.split('"').next().unwrap_or("")))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn there_are_at_least_sixteen_icons_with_distinct_names() {
        assert!(ALL.len() >= 16);
        let mut names: Vec<&str> = ALL.iter().map(|(n, _)| *n).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ALL.len());
    }

    #[test]
    fn every_icon_reads() {
        for (name, svg) in ALL {
            assert!(Icon::from_svg(svg).is_some(), "{name}");
        }
    }

    #[test]
    fn the_set_uses_every_path_command_absolute_and_relative() {
        let d = path_data();
        for cmd in "MLHVCSQTAZ".chars().chain("mlhvcsqtaz".chars()) {
            assert!(d.contains(cmd), "no {cmd} in the set");
        }
    }

    /// Every icon is drawn inside its view box, so at 96 px the outer ring of
    /// pixels stays empty. A stroke cut by the box would show up there.
    #[test]
    fn nothing_is_cut_off_at_the_edge_of_the_box() {
        const N: usize = 96;
        for (name, svg) in ALL {
            let mask = Icon::from_svg(svg).unwrap().rasterize(N as u32, N as u32);
            for i in 0..N {
                let edges = [mask[i], mask[(N - 1) * N + i], mask[i * N], mask[i * N + N - 1]];
                assert!(edges.iter().all(|&v| v <= 8), "{name} reaches the box edge at {i}");
            }
        }
    }

    #[test]
    fn the_set_uses_both_fill_rules_strokes_fills_and_every_shape_element() {
        let all: String = ALL.iter().map(|(_, svg)| *svg).collect();
        assert!(all.contains(r#"fill-rule="evenodd""#));
        assert!(all.contains(r#"stroke="black""#) && all.contains(r#"fill="none""#));
        for element in ["<circle", "<ellipse", "<rect", "<line", "<polyline", "<polygon", "<path"] {
            assert!(all.contains(element), "no {element}");
        }
    }
}
