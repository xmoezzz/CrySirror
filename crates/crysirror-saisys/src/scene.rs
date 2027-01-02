// SPDX-License-Identifier: MPL-2.0
//! Native surface slots, time selectors and TScenario stand anchors. The
//! shared layer host owns decoded images, composition and text layout.
use super::*;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Scene {
    actors: [Actor; 4],
    pub(super) background: Option<String>,
    sub: Option<String>,
    pub(super) sprite: Option<String>,
    pub(super) minutes: i32,
    pub(super) day: i32,
    pub(super) window_off: bool,
    pub(super) effect: u32,
    pub(super) event: u32,
    pub(super) select: i32,
    pub(super) quiz: Vec<String>,
    pub(super) items: Vec<String>,
    pub(super) panel: [bool; 5],
    pub(super) rank: String,
}
#[derive(Default, Serialize, Deserialize)]
struct Actor {
    asset: Option<String>,
    anchor: Option<i32>,
}

fn anchor(raw: &str) -> Result<Option<i32>> {
    let x = match raw {
        "off" | "-1" => return Ok(None),
        "lleft" => 112,
        "left" => 160,
        "center" => 320,
        "right" => 480,
        "rright" => 528,
        v => v.parse().context("expected stand position")?,
    };
    ensure!(x >= 0, "negative stand coordinate");
    Ok(Some(x))
}
fn off(s: &str) -> bool {
    matches!(s, "off" | "なし")
}
impl Scene {
    pub(super) fn valid(&self, root: &str) -> bool {
        self.day >= 0
            && (0..1440).contains(&self.minutes)
            && self.quiz.len() <= 4096
            && self.items.len() <= 4096
            && self
                .quiz
                .iter()
                .chain(&self.items)
                .all(|item| item.len() < 256)
            && self
                .actors
                .iter()
                .map(|a| &a.asset)
                .chain([&self.sprite, &self.background, &self.sub])
                .flatten()
                .all(|asset| {
                    asset
                        .strip_prefix(root)
                        .and_then(|s| s.strip_prefix('/'))
                        .is_some_and(|name| name.len() <= 255)
                        && VfsPath::new(Mount::Asset, asset).is_ok_and(|p| p.relative() == asset)
                })
            && self.actors.iter().all(|a| a.anchor.is_none_or(|x| x >= 0))
    }
    // 0x4180C4 distinguishes morning/day but exback chooses the same
    // operand in both cases. 'just' always advances, including equal times.
    pub(super) fn time(&mut self, id: u8, text: &str) -> Result<()> {
        let (hour, minute) = text.split_once(':').context("expected hour:minute")?;
        let m = hour
            .parse::<i32>()?
            .checked_mul(60)
            .and_then(|n| n.checked_add(minute.parse().ok()?))
            .context("invalid time")?;
        ensure!(m >= 0 && (id == 38 || m < 1440), "invalid clock value");
        let t = if id == 38 {
            self.minutes.checked_add(m).context("time overflow")?
        } else if m <= self.minutes {
            m + 1440
        } else {
            m
        };
        self.day = self.day.checked_add(t / 1440).context("day overflow")?;
        self.minutes = t % 1440;
        Ok(())
    }
    pub(super) fn select_asset<'a>(
        &self,
        id: u8,
        a: &[&'a str],
        registers: &registers::Registers,
    ) -> Result<&'a str> {
        let index = match id {
            1 | 24 | 74 if a.get(1).is_some_and(|s| !s.is_empty()) => match self.minutes {
                300..=959 => 0,
                960..=1139 => 1,
                _ => 2,
            },
            7..=10 if a.len() > 1 => registers.get("f魅由レベル")?.clamp(0, 2) as usize,
            2 | 11..=14 => {
                let n = registers.get(a[0])?.max(0) as usize;
                if n + 1 < a.len() { n + 1 } else { 1 }
            }
            _ => 0,
        };
        a.get(index).copied().context("missing image operand")
    }
    pub(super) fn graphic(
        &mut self,
        root: &str,
        id: u8,
        a: &[&str],
        registers: &registers::Registers,
    ) -> Result<()> {
        if id == 21 {
            for actor in &mut self.actors {
                actor.anchor = None;
            }
            return Ok(());
        }
        if (15..=18).contains(&id) {
            self.actors[id as usize - 15].anchor = anchor(a[0])?;
            return Ok(());
        }
        let name = self.select_asset(id, a, registers)?;
        ensure!(
            name.len() <= 255 && !name.is_empty(),
            "invalid image operand"
        );
        let file = VfsPath::new(Mount::Asset, &format!("{root}/{}", name.replace('\\', "/")))?;
        let asset = file.relative().to_owned();
        match id {
            0..=2 => {
                if !off(name) {
                    self.background = Some(asset);
                    self.effect = 3;
                }
            }
            3..=14 => {
                let actor = &mut self.actors[(id as usize - 3) % 4];
                if off(name) {
                    actor.anchor = None;
                } else {
                    actor.asset = Some(asset);
                }
            }
            22 => {
                if !off(name) {
                    self.sprite = Some(asset);
                }
            }
            23 | 24 => {
                if !off(name) {
                    self.sub = Some(asset);
                }
            }
            _ => bail!("unexpected graphics selector {id}"),
        }
        Ok(())
    }
    pub(super) fn layers(
        &self,
        id: ClientId,
        h: &mut dyn HostServices,
        text: &str,
    ) -> Result<Vec<Value>> {
        let mut ops = self.visuals(id, h)?;
        ops.extend(self.message(text));
        Ok(ops)
    }
    pub(super) fn message(&self, text: &str) -> Vec<Value> {
        let mut ops = vec![];
        if !self.window_off {
            ops.push(json!({"op":"put","layer":{"id":16,"order":[16,0],"rect":[0,350,640,130],"paint":{"kind":"solid","color":[0,0,0,180]}}}));
            ops.push(json!({"op":"put","layer":{"id":17,"order":[17,0],"rect":[18,364,604,110],"paint":{"kind":"text","text":text,"size":20,"font":"default"}}}));
        }
        ops
    }
    pub(super) fn visuals(&self, id: ClientId, h: &mut dyn HostServices) -> Result<Vec<Value>> {
        let mut ops = vec![];
        if let Some(bg) = &self.background {
            ops.push(image(10, bg, None));
        }
        for (i, actor) in self.actors.iter().enumerate() {
            let layer = 11 + i as u32;
            if let (Some(path), Some(x)) = (&actor.asset, actor.anchor) {
                let [w, ht] = h.image_size(id, path)?;
                ensure!(w <= 8192 && ht <= 8192, "actor dimensions");
                let mut op = image(layer, path, None);
                op["layer"]["rect"] = json!([x - w as i32 / 2, 480 - ht as i32, w, ht]);
                ops.push(op);
            }
        }
        Ok(ops)
    }
}

#[test]
fn selectors_and_stands() {
    let mut scene = Scene::default();
    let regs = registers::Registers::default();
    for (hour, suffix) in [
        ("4:59", "night"),
        ("5:00", "day"),
        ("16:00", "eve"),
        ("19:00", "night"),
    ] {
        scene.time(39, hour).unwrap();
        scene
            .graphic("grd", 1, &["day", "eve", "night"], &regs)
            .unwrap();
        assert_eq!(scene.background, Some(format!("grd/{suffix}")));
    }
    scene.time(39, "19:00").unwrap();
    assert_eq!(scene.day, 1);
    scene.time(38, "05:00").unwrap();
    assert_eq!(scene.minutes, 0);
    assert_eq!(scene.day, 2);
    scene.graphic("grd", 3, &["hero"], &regs).unwrap();
    scene.graphic("grd", 15, &["rright"], &regs).unwrap();
    assert_eq!(scene.actors[0].anchor, Some(528));
    scene.graphic("grd", 21, &[], &regs).unwrap();
    assert_eq!(scene.actors[0].anchor, None);
    assert_eq!(scene.actors[0].asset.as_deref(), Some("grd/hero"));
    assert!(scene.graphic("grd", 3, &["../escape"], &regs).is_err());
}
