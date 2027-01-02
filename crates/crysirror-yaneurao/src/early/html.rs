// SPDX-License-Identifier: MPL-2.0
use super::*;

#[derive(Default)]
pub(super) struct Tables {
    bg: Vec<String>,
    actor: Vec<String>,
    face: Vec<String>,
    se: Vec<String>,
    bgm: Vec<String>,
    name: Vec<String>,
}
fn field<'a>(fields: &'a [String], n: usize, key: &str) -> Result<&'a String> {
    fields
        .get(n)
        .with_context(|| format!("bad {key} index {n}"))
}
impl Tables {
    pub(super) fn load(
        book: &mut Book,
        fs: &dyn ClientStorage,
        check: &dyn Fn() -> Result<()>,
    ) -> Result<Self> {
        let cfg = |file: &str| decode(&book.read(fs, &format!("cfg/{file}"), check)?);
        let define = |key: &str| -> Result<Vec<String>> {
            let text = cfg(&format!("{key}_define.txt"))?;
            Ok(text
                .lines()
                .filter_map(|l| {
                    l.split("//")
                        .next()?
                        .split_whitespace()
                        .next()
                        .map(str::to_owned)
                })
                .collect())
        };
        let definition = cfg("layout_define.txt")?;
        let tables = Self {
            bg: define("bg")?,
            actor: define("sc")?,
            face: define("face")?,
            se: define("se")?,
            bgm: define("bgm")?,
            name: if definition
                .lines()
                .any(|s| s.trim_start().starts_with("#NAME_DEFINE"))
            {
                define("name")?
            } else {
                vec![]
            },
        };
        let mut layout = Layout::parse(&definition)?;
        if let Some((path, _, _)) = &mut layout.prompt {
            let buttons = define("button")?;
            *path = buttons
                .get(12)
                .context("missing message prompt entry")?
                .clone();
            if path == "未定義" {
                layout.prompt = None;
            }
        }
        let scenarios = cfg("scenario.csv")?;
        let events = cfg("event_list.csv")?;
        book.layout = layout;
        for (i, line) in scenarios.lines().enumerate() {
            let (name, _) = line.split_once(',').context("invalid scenario row")?;
            ensure!(!name.contains(['/', ':', '\\']), "bad scenario name");
            book.names
                .insert(i.try_into()?, format!("scn/{}.html", name.trim()));
        }
        let mut dates = vec![];
        for row in events.lines() {
            let mut args = row.split(',').map(str::trim);
            let mut next =
                || -> Result<i32> { Ok(args.next().context("missing event column")?.parse()?) };
            let (id, day, month) = (next()?, next()?, next()?);
            let (phase, _, owner) = (next()?, next()?, next()?);
            // Only fixed, shared calendar entries are unconditional. A dated
            // character event or one of the alternative EDs must not leak in.
            let number = u16::try_from(id)?;
            let script = book.names.get(&number).context("unknown event scenario")?;
            if day > 0
                && month > 0
                && owner == 5
                && !script.to_ascii_lowercase().starts_with("scn/ed_")
            {
                dates.push((month, day, phase, number));
            }
        }
        dates.sort();
        book.schedule = dates.into_iter().map(|(_, _, _, n)| n).collect();
        ensure!(
            book.schedule.first() == Some(&0),
            "HTML opening event missing"
        );
        Ok(tables)
    }
    pub(super) fn parse(&self, doc: &str) -> Result<Vec<Op>> {
        let lower = doc.to_ascii_lowercase();
        let at = lower.find("<body>").context("missing body")? + 6;
        let end = lower[at..].find("</body>").map_or(doc.len(), |n| at + n);
        let mut ops = vec![];
        let mut branches = vec![];
        let mut line = String::new();
        for fragment in doc[at..end].split('<').skip(1) {
            let (tag, text) = fragment.split_once('>').context("unclosed HTML command")?;
            let mut args = tag.split_whitespace();
            let name = args.next().context("missing tag")?.to_ascii_lowercase();
            let mut number = || {
                args.next()
                    .and_then(|s| s.trim_end_matches('!').parse::<i32>().ok())
            };
            let arg = number();
            let n = usize::try_from(arg.unwrap_or(0))?;
            let extra = number();
            let asset =
                |table: &Vec<String>| -> Result<String> { Ok(field(table, n, &name)?.clone()) };
            match name.as_str() {
                "nameplate" => {
                    if !self.name.is_empty() {
                        ops.push(Op::Name(asset(&self.name)?))
                    }
                }
                "facemark" => ops.push(Op::Face(asset(&self.face)?)),
                "bgcg" => {
                    if arg.is_some() {
                        ops.push(Op::Image(0, 320, asset(&self.bg)?));
                    }
                    if let Some(style) = extra {
                        ops.push(Op::Effect(style as u8, 1));
                    }
                }
                "standcharain" => {
                    let slot = match extra {
                        Some(slot @ 0..=2) => slot as usize,
                        _ => 1,
                    };
                    ops.push(Op::Image(
                        slot + 1,
                        160 * (slot as i32 + 1),
                        asset(&self.actor)?,
                    ))
                }
                "standcharaout" => {
                    ensure!(n < 3, "invalid actor slot");
                    ops.push(Op::Clear(n + 1));
                }
                "bgmplay" => ops.push(Op::Audio(0, asset(&self.bgm)?, true)),
                "bgmstop" => ops.push(Op::Stop(0)),
                "seplay" => {
                    if extra.is_some_and(|x| x < 0) {
                        ops.push(Op::Stop(1))
                    } else {
                        ops.push(Op::Audio(1, asset(&self.se)?, extra == Some(1)))
                    }
                }
                "br" => line.push('\n'),
                "hr" => ops.push(Op::Line(std::mem::take(&mut line))),
                "if" => {
                    branches.push(ops.len());
                    ops.push(Op::If(n.try_into()?, 0));
                }
                "else" => {
                    let i = branches.pop().context("orphan else")?;
                    let after = ops.len() + 1;
                    let Op::If(_, dest) = &mut ops[i] else {
                        bail!("duplicate else")
                    };
                    *dest = after;
                    branches.push(ops.len());
                    ops.push(Op::Jump(0));
                }
                "endif" => {
                    let i = branches.pop().context("orphan endif")?;
                    close(&mut ops, i)?;
                }
                _ => bail!("unsupported scenario tag {name}"),
            }
            line.push_str(
                &text
                    .trim_matches(['\r', '\n', '\t'])
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&nbsp;", " ")
                    .replace("&amp;", "&"),
            );
            ensure!(
                ops.len() < 65536 && line.len() < 8192,
                "HTML scenario limit"
            );
        }
        if !line.is_empty() {
            ops.push(Op::Line(line))
        }
        // A final else can run up to the end of the document.
        for i in branches {
            close(&mut ops, i)?;
        }
        Ok(ops)
    }
}
fn close(ops: &mut [Op], i: usize) -> Result<()> {
    let end = ops.len();
    match &mut ops[i] {
        Op::If(_, dest) | Op::Jump(dest) => *dest = end,
        _ => bail!("invalid conditional"),
    };
    Ok(())
}
#[derive(Default)]
pub(super) struct Layout {
    pub prompt: Option<(String, [i32; 2], u64)>,
    pub panel: [i32; 2],
    pub image: String,
    pub origin: [i32; 2],
    pub face: [i32; 2],
    pub name: [i32; 2],
    pub size: i32,
    pub gap: i32,
    width: i32,
    space: i32,
    prohibit: String,
}
impl Layout {
    fn parse(source: &str) -> Result<Self> {
        let mut layout = Self::default();
        for line in source.lines() {
            let mut words = line.split_whitespace();
            let Some(key) = words.next() else { continue };
            let mut number = || -> Result<i32> {
                let n = words
                    .next()
                    .context("missing message layout value")?
                    .parse()?;
                ensure!((0..=640).contains(&n), "invalid message coordinate");
                Ok(n)
            };
            match key.to_ascii_lowercase().as_str() {
                "#mes_parts" => {
                    layout.panel = [number()?, number()?];
                    layout.image = words.next().context("missing message panel")?.to_owned();
                }
                "#mes_next" => {
                    let pos = [number()?, number()?];
                    let ticks = number()?.max(1) as u64;
                    layout.prompt = Some((String::new(), pos, ticks * 1000 / 30));
                }
                "#mes_xy" => layout.origin = [number()?, number()?],
                "#facemark" => layout.face = [number()?, number()?],
                "#nameplate" => layout.name = [number()?, number()?],
                "#mes_width" => layout.width = number()?,
                "#mes_fontsize" => layout.size = number()?,
                "#mes_height" => layout.gap = number()?,
                "#mes_space" => layout.space = number()?,
                "#prohibitstring" => layout.prohibit = words.next().unwrap_or_default().to_owned(),
                _ => {}
            }
        }
        ensure!(
            layout.width > 0
                && layout.size > 0
                && !layout.image.is_empty()
                && layout.origin[0] < 640
                && layout.origin[1] < 480,
            "invalid HTML message layout"
        );
        Ok(layout)
    }
    pub fn lines(&self, message: &str) -> Result<Vec<String>> {
        use crysirror_text::grid::{CellCursor, CellLayoutOptions, layout_cells};
        // mes_width limits the start of the last normal cell. The shared
        // grid compares its end. Keep one extra cell for kinsoku punctuation.
        let pitch = self.size + self.space;
        let width = (self.width + pitch - 1) / pitch * pitch;
        let options = CellLayoutOptions {
            bounds: [width, 480 - self.origin[1]],
            size: self.size,
            spacing: [self.space, self.gap],
            half_width: true,
            half_spacing: true,
            hanging: self.size + self.space,
            forbidden_line_start: self.prohibit.clone(),
            indent_pairs: vec![],
            cell_widths: vec![],
        };
        let page = layout_cells(message, &options, &mut CellCursor::at_start())?;
        let mut lines = Vec::new();
        for g in page.glyphs {
            let i = (g.position[1] / (self.size + self.gap)) as usize;
            if lines.len() <= i {
                lines.resize_with(i + 1, String::new);
            }
            lines[i].push(g.character);
        }
        Ok(lines)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tags_and_branch_destinations() {
        let t = Tables::default();
        let ops = t
            .parse("<BODY><if 4>One<BR>two<hr><else>Three<HR><endif></body>")
            .unwrap();
        assert!(
            matches!(ops.as_slice(),[Op::If(4,3),Op::Line(a),Op::Jump(4),Op::Line(b)] if a=="One\ntwo" && b=="Three")
        );
        assert!(t.parse("<body><BGCG 99>").is_err());
    }

    #[test]
    fn layout_uses_the_native_grid() {
        let layout=Layout::parse("#mes_parts 8 334 ui/frame.yga\n#mes_width 460\n#mes_xy 147 361\n#mes_fontsize 24\n#mes_space 2\n#mes_Height 5\n#ProhibitString 。").unwrap();
        let full = "字".repeat(18);
        let lines = layout.lines(&format!("{full}。次\n行")).unwrap();
        assert_eq!(
            lines,
            [format!("{full}。"), "次".to_owned(), "行".to_owned()]
        );
    }
    #[test]
    fn zero_based_graphics_and_disabled_nameplates() {
        let table = Tables {
            bg: vec!["background".into()],
            actor: vec!["actor".into()],
            ..Default::default()
        };
        let code = table
            .parse(
                "<body><BGCG 0><StandCharaIn 0 2><NamePlate 0>A&amp;B<HR><StandCharaOut 2></body>",
            )
            .unwrap();
        assert!(
            matches!(code.as_slice(),[Op::Image(0,320,_),Op::Image(3,480,_),Op::Line(s),Op::Clear(3)] if s=="A&B")
        );
        assert!(table.parse("<body><else>").is_err());
        assert!(table.parse("<body><unknown>").is_err());
    }
}
