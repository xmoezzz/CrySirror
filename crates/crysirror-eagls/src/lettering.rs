// SPDX-License-Identifier: MPL-2.0
//! CHANGE.exe 42cd02 stores two face/edge pairs. 422425 and HENSIN-PKP
//! 4223f4 select a pair by the decimal ID after '&', before marking it read.
//! 40a446, 40a4e5, 40a585, 40a5f4 and 40a64c change the current run.
use crate::{registers::Registers, scene::Scene};
use anyhow::{Result, ensure};
use crysirror_text::grid::{
    CellCursor, CellGlyph, CellGroup, CellLayoutOptions, layout_cell_groups,
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Default)]
struct Style {
    face: [u8; 3],
    edge: [u8; 3],
    slot: i32,
}

fn rgb(args: &str, regs: &Registers) -> Result<[u8; 3]> {
    let mut values = args.split(',');
    let mut color = [0; 3];
    for c in &mut color {
        *c = regs.int(
            values
                .next()
                .ok_or_else(|| anyhow::anyhow!("missing EAGLS color component"))?
                .trim(),
        )? as u8;
    }
    ensure!(values.next().is_none(), "invalid EAGLS color");
    Ok(color)
}

fn rgba([r, g, b]: [u8; 3], alpha: i32) -> [u8; 4] {
    [r, g, b, alpha.clamp(0, 255) as u8]
}

#[derive(Clone, Copy)]
struct Font {
    pixels: i32,
    cell: i32,
    spacing: i32,
    leading: i32,
    alpha: i32,
    outline: bool,
    edge_alpha: i32,
}
impl Font {
    fn get(scene: &Scene, slot: i32, fallback: i32) -> Self {
        let f = scene
            .fonts
            .get(&slot)
            .or_else(|| scene.fonts.get(&0))
            .copied()
            .unwrap_or([fallback, 0, fallback, 0, 0, 255, 0, 255]);
        let pixels = f[0].clamp(1, 256);
        Self {
            pixels,
            cell: if f[2] > 0 { f[2].min(512) } else { pixels },
            spacing: f[3].clamp(-511, 512),
            leading: f[4].clamp(-511, 512),
            alpha: f[5],
            outline: f[6] == 1,
            edge_alpha: f[7],
        }
    }
}

fn walk(
    text: &str,
    regs: &Registers,
    normal: Style,
    mut emit: impl FnMut(char, Style),
) -> Result<()> {
    let mut style = normal;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let mut ch = c;
        if c == '('
            && matches!(rest.as_bytes().get(1), Some(b'=' | b')'))
            && let Some((tag, after)) = rest.split_once(')')
        {
            let (op, args) = tag.split_once('=').unwrap_or((tag, ""));
            let handled = match op.as_bytes() {
                [b'c' | b'C'] if !args.is_empty() => {
                    style.face = rgb(args, regs)?;
                    true
                }
                [b's' | b'S'] if !args.is_empty() => {
                    style.edge = rgb(args, regs)?;
                    true
                }
                [b'f' | b'F'] if !args.is_empty() => {
                    style.slot = regs.int(args.trim())?;
                    true
                }
                [b'r' | b'R'] => {
                    style = normal;
                    true
                }
                [b'e' | b'E'] => {
                    ch = '\n';
                    true
                }
                _ => false,
            };
            if handled {
                rest = after;
                if ch != '\n' {
                    continue;
                }
            }
        }
        if ch == '\r' {
            continue;
        }
        emit(ch, style);
    }
    Ok(())
}

// The history and animation clocks consume visible characters only.
// Keep the original string in the VM for redraws and script queries.
pub(super) fn plain(text: &str, regs: &Registers) -> Result<String> {
    let mut output = String::with_capacity(text.len());
    walk(text, regs, Style::default(), |ch, _| output.push(ch))?;
    Ok(output)
}

pub(super) fn paint(
    scene: &Scene,
    regs: &Registers,
    slot: i32,
    text: &str,
    area: [i32; 4],
    fallback: i32,
    read: bool,
) -> Result<Value> {
    let pair = if read { 2 } else { 0 };
    let normal = Style {
        face: scene.colors[pair],
        edge: scene.colors[pair + 1],
        slot,
    };
    let base = Font::get(scene, slot, fallback);
    let mut groups = Vec::new();
    let mut styles = Vec::new();
    walk(text, regs, normal, |ch, style| {
        let font = Font::get(scene, style.slot, fallback);
        let mut cells = Vec::new();
        let mut advance = 0;
        if ch != '\n' {
            let half = ch.is_ascii() || ('\u{ff61}'..='\u{ff9f}').contains(&ch);
            let cell = if half {
                (font.cell / 2).max(1)
            } else {
                font.cell
            };
            cells.push(CellGlyph {
                character: ch,
                position: [0, font.pixels],
            });
            styles.push((style, font));
            advance = (cell + font.spacing).max(1);
        }
        groups.push(CellGroup {
            glyphs: cells,
            advance,
            reset_before: None,
            automatic_wrap: true,
            break_before: false,
            break_after: ch == '\n',
        });
    })?;
    let options = CellLayoutOptions {
        bounds: [area[2], area[3]],
        size: base.cell,
        spacing: [0, base.leading.max(1 - base.cell)],
        half_width: true,
        half_spacing: false,
        hanging: 0,
        forbidden_line_start: String::new(),
        indent_pairs: vec![],
        cell_widths: vec![],
    };
    let layout = layout_cell_groups(&groups, &options, &mut CellCursor::at_start(), false)?;
    let glyphs = layout
        .glyphs
        .into_iter()
        .zip(styles)
        .map(|(g, (style, font))| {
            let mut glyph = json!({
                "character": g.character,
                "baseline": g.position,
                "size": font.pixels,
                "color": rgba(style.face, font.alpha),
            });
            // The native edge pass at 409535 visits all eight adjacent pixels.
            if font.outline {
                glyph["style"] = json!({"outline": {
                    "kernel": "square",
                    "radius": 1,
                    "color": rgba(style.edge, font.edge_alpha),
                }});
            }
            glyph
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "kind": "glyph_run", "font": "default", "size": base.pixels,
        "color": rgba(normal.face, base.alpha), "glyphs": glyphs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paired_colors_inline_overrides_and_font_flags() -> Result<()> {
        let mut scene = Scene::new([800, 600]);
        let mut regs = Registers::default();
        regs.declare("_blue", 0)?;
        regs.put("_blue", 13)?;
        scene.colors = [[255, 255, 255], [0, 0, 0], [103, 242, 255], [1, 2, 3]];
        scene.fonts.insert(0, [18, 0, 18, 0, 15, 255, 1, 192]);
        scene.fonts.insert(2, [23, 0, 23, 0, 0, 255, 0, 255]);
        for (read, i) in [(false, 0), (true, 2)] {
            let p = paint(
                &scene,
                &regs,
                0,
                "甲(c=255,0,_blue)(S=4,5,6)乙(F=2)丙(R)(E)丁",
                [0, 0, 300, 100],
                16,
                read,
            )?;
            let g = p["glyphs"].as_array().unwrap();
            assert_eq!(g.len(), 4);
            for k in [0, 3] {
                assert_eq!(g[k]["color"], json!(rgba(scene.colors[i], 255)));
                assert_eq!(
                    g[k]["style"]["outline"]["color"],
                    json!(rgba(scene.colors[i + 1], 192))
                );
            }
            assert_eq!(g[1]["color"], json!([255, 0, 13, 255]));
            assert_eq!(g[1]["style"]["outline"]["color"], json!([4, 5, 6, 192]));
            assert_eq!(g[2]["size"], 23);
            assert!(g[2].get("style").is_none());
            assert_eq!(g[3]["baseline"], json!([0, 51]));
        }
        Ok(())
    }
}
