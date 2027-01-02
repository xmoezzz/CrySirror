// SPDX-License-Identifier: MPL-2.0
//! 110 loads the normal, focused and label planes into Gra 100..102.
//! 111 and 112 supply absolute screen rectangles, not image coordinates.
use crate::{Player, scene::Scene, vm::State};
use anyhow::{Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    region_map::{RegionMap, RegionMapQuery, RegionMapState},
    service::{HostServices, InputFrame, buttons},
    vm::VmYield,
};
use crysirror_tasks::Task;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Drawn {
    frame: bool,
    name: bool,
    focus: bool,
}
const FRAME: u32 = 5360;
const NAME: u32 = 5361;
const FOCUS: u32 = 5362;
const ADVANCE: u64 = buttons::MOUSE_LEFT | buttons::MOUSE_MIDDLE | buttons::ENTER | buttons::DOWN;
const HIDE: u64 = buttons::MOUSE_RIGHT | buttons::SPACE;
const LOG: u64 = buttons::WHEEL_UP | buttons::UP;

#[derive(Serialize, Deserialize)]
pub(super) struct Line {
    #[serde(default)]
    pub number: Option<u32>,
    pub owner: usize,
    pub speaker: String,
    pub hidden: bool,
    pub auto_at: u64,
}

#[derive(Default)]
pub(super) struct Window {
    map: Option<(String, Stage)>,
    pressed: Option<(u64, [i32; 2])>,
    pub hover: u32,
}
enum Stage {
    Read(Box<dyn RegionMapQuery>),
    Index(Task<Buttons>),
    Ready(Buttons),
}
struct Buttons {
    map: RegionMap,
    bounds: std::collections::BTreeMap<u32, [u32; 4]>,
}

fn rect(v: &[i32]) -> Option<[i32; 4]> {
    let w = v[2].checked_sub(v[0])?;
    let h = v[3].checked_sub(v[1])?;
    (w > 0 && h > 0 && w <= 8192 && h <= 8192).then_some([v[0], v[1], w, h])
}
pub(super) fn frame(scene: &Scene) -> Option<[i32; 4]> {
    if scene.message_modes[1] == 0 {
        return None;
    }
    rect(&scene.dialogue?)
}

impl Window {
    pub fn pending(&self) -> bool {
        matches!(self.map, Some((_, Stage::Read(_) | Stage::Index(_))))
    }

    // Decode once per skin. The bounds only crop the hover art. Hit tests
    // always use the actual label, including transparent holes in a button.
    pub(super) fn prepare(
        &mut self,
        host: &mut dyn HostServices,
        client: crysirror_core::state::ClientId,
        pool: &crysirror_tasks::TaskPool,
        path: &str,
    ) -> Result<bool> {
        if self.map.as_ref().is_none_or(|(p, _)| p != path) {
            let path = VfsPath::new(Mount::Asset, path)?;
            let query = host.image_metadata(client)?.begin_region_map(&path, None)?;
            self.map = Some((path.relative().to_owned(), Stage::Read(query)));
        }
        let stage = &mut self.map.as_mut().unwrap().1;
        match stage {
            Stage::Read(query) => match query.poll()? {
                RegionMapState::Failed(e) => return Err(e.into()),
                RegionMapState::Pending => {}
                RegionMapState::Ready(map) => {
                    let [w, h] = map.size();
                    ensure!(
                        map.client() == client.0 && u64::from(w) * u64::from(h) <= 4 * 1024 * 1024,
                        "invalid EAGLS message map"
                    );
                    *stage = Stage::Index(pool.spawn(move |cancel| {
                        let mut bounds = std::collections::BTreeMap::new();
                        for y in 0..h {
                            cancel.check()?;
                            for (x, k) in
                                map.labels(client.0, [0, y, w, 1])?.into_iter().enumerate()
                            {
                                if k == 0 {
                                    continue;
                                }
                                let x = x as u32;
                                let b = bounds.entry(k).or_insert([x, y, x + 1, y + 1]);
                                b[0] = b[0].min(x);
                                b[2] = b[2].max(x + 1);
                                b[3] = y + 1;
                            }
                        }
                        Ok(Buttons { map, bounds })
                    })?);
                }
            },
            Stage::Index(task) => {
                if let Some(buttons) = task.poll_owner()? {
                    *stage = Stage::Ready(buttons);
                }
            }
            Stage::Ready(_) => {}
        }
        Ok(!self.pending())
    }
    pub(super) fn bounds(&self, label: u32) -> Option<[i32; 4]> {
        let (_, Stage::Ready(buttons)) = self.map.as_ref()? else {
            return None;
        };
        let [l, t, r, b] = *buttons.bounds.get(&label)?;
        Some([l as i32, t as i32, (r - l) as i32, (b - t) as i32])
    }
    pub(super) fn hit(&self, client: u32, area: [i32; 4], at: [i32; 2]) -> Result<u32> {
        let Some((_, Stage::Ready(buttons))) = &self.map else {
            return Ok(0);
        };
        let mut pixel = [0i64; 2];
        for i in 0..2 {
            let offset = i64::from(at[i]) - i64::from(area[i]);
            if !(0..i64::from(area[i + 2])).contains(&offset) {
                return Ok(0);
            }
            pixel[i] = offset * i64::from(buttons.map.size()[i]) / i64::from(area[i + 2]);
        }
        Ok(buttons.map.get(client, pixel)?)
    }
    fn focus(&self, scene: &Scene, label: u32) -> Option<Value> {
        let [x, y, w, h] = frame(scene)?;
        let (asset, size) = scene.source(101)?;
        let (_, Stage::Ready(buttons)) = self.map.as_ref()? else {
            return None;
        };
        if size != buttons.map.size() {
            return None;
        }
        let [l, t, r, b] = *buttons.bounds.get(&label)?;
        let u = |i: u32| i as f32 / size[0] as f32;
        let v = |i: u32| i as f32 / size[1] as f32;
        Some(json!({"op":"put","layer":{"id":FOCUS,"order":[1,1],
            "rect":[x as f32+u(l)*w as f32,y as f32+v(t)*h as f32,u(r-l)*w as f32,v(b-t)*h as f32],
            "uv":[u(l),v(t),u(r),v(b)],"paint":{"kind":"image","asset":asset}}}))
    }
}

fn remove(id: u32) -> Value {
    json!({"op":"remove","id":id})
}
fn line_ops(state: &State, [w, h]: [u32; 2], read: bool) -> Result<Vec<Value>> {
    let mut ops = Vec::new();
    let Some(line) = state.line.as_ref().filter(|l| !l.hidden) else {
        return Ok(ops);
    };
    let scene = &state.scene;
    if let Some(area) = frame(scene)
        && let Some((path, _)) = scene.source(100)
    {
        ops.push(
            json!({"op":"put","layer":{"id":FRAME,"order":[1,0],"rect":area,
            "opacity":scene.message_modes[2].clamp(0,255),"paint":{"kind":"image","asset":path}}}),
        );
    }
    let body = scene.dialogue.and_then(|m| rect(&m[4..])).unwrap_or([
        (w / 16) as i32,
        (3 * h / 4) as i32,
        (w * 7 / 8) as i32,
        (h / 4) as i32,
    ]);
    let text = |id: u32, area: [i32; 4], font: i32, s: &str| -> Result<Value> {
        let paint =
            crate::lettering::paint(scene, &state.regs, font, s, area, (h / 30) as i32, read)?;
        Ok(json!({"op":"put","layer":{"id":id,"order":[1,2],"rect":area,"paint":paint}}))
    };
    let mut body_text = state.message.clone();
    if !line.speaker.is_empty() {
        if let Some(area) = scene.name_window.and_then(|m| rect(&m[4..])) {
            if scene.message_modes[0] != 0 {
                ops.push(text(NAME, area, 1, &line.speaker)?);
            }
        } else {
            body_text = format!("{}\n{body_text}", line.speaker);
        }
    }
    ops.push(text(1, body, 0, &body_text)?);
    Ok(ops)
}
impl State {
    // A fast reader may spend several ticks between lines loading a new
    // event or voice. Consume the stop edge before an audio or Gra wait
    // latches it as a script click.
    pub(super) fn interrupt_reading(&mut self, input: InputFrame) -> Result<bool> {
        let edge = input.buttons_pressed | (input.buttons_down & !self.previous);
        if edge & (ADVANCE | HIDE) == 0 || self.line.is_some() || self.system.pending() {
            return Ok(false);
        }
        if self.regs.int(":SkipFlg")? == 0
            && self.regs.int(":SuperSkipFlg")? == 0
            && self.regs.int(":AutoFlg")? == 0
        {
            return Ok(false);
        }
        self.previous = input.buttons_down;
        self.stop_reading()?;
        Ok(true)
    }
}
impl Player {
    fn message_ops(&self, host: &mut dyn HostServices, ops: Vec<Value>) -> Result<()> {
        host.submit_engine(self.client, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        Ok(())
    }
    fn replace_message(&mut self, host: &mut dyn HostServices, mut ops: Vec<Value>) -> Result<()> {
        let has = |id| ops.iter().any(|v| v["layer"]["id"] == id);
        let next = Drawn {
            frame: has(FRAME),
            name: has(NAME),
            focus: false,
        };
        let visible = has(1);
        let old = &self.state.drawn;
        for (id, drop) in [
            (FRAME, old.frame && !next.frame),
            (NAME, old.name && !next.name),
            (FOCUS, old.focus),
            (1, self.message_visible && !visible),
        ] {
            if drop {
                ops.push(remove(id));
            }
        }
        if !ops.is_empty() {
            self.message_ops(host, ops)?;
        }
        self.state.drawn = next;
        self.message_visible = visible;
        self.window.hover = 0;
        self.window.pressed = None;
        Ok(())
    }
    pub(super) fn show_message(&mut self, host: &mut dyn HostServices) -> Result<()> {
        let read = self.progress.enabled()
            && self
                .state
                .line
                .as_ref()
                .is_some_and(|l| self.progress.seen(l.number));
        self.replace_message(host, line_ops(&self.state, self.config.canvas, read)?)
    }
    pub(super) fn hide_message(&mut self, host: &mut dyn HostServices) -> Result<()> {
        self.replace_message(host, vec![])
    }
    pub(super) fn focus_message(&mut self, host: &mut dyn HostServices, focus: u32) -> Result<()> {
        if self.window.hover == focus && (focus != 0 || !self.state.drawn.focus) {
            return Ok(());
        }
        if let Some(op) = self.window.focus(&self.state.scene, focus) {
            self.message_ops(host, vec![op])?;
            self.state.drawn.focus = true;
        } else if self.state.drawn.focus {
            self.message_ops(host, vec![remove(FOCUS)])?;
            self.state.drawn.focus = false;
        }
        self.window.hover = focus;
        Ok(())
    }
    pub(super) fn dialogue_step(
        &mut self,
        host: &mut dyn HostServices,
        input: InputFrame,
    ) -> Result<Option<VmYield>> {
        let Some(line) = self.state.line.as_ref() else {
            return Ok(None);
        };
        let mut pressed = input.buttons_pressed | (input.buttons_down & !self.state.previous);
        self.state.previous = input.buttons_down;
        let now = host.now_ms();
        let wait = Some(VmYield::BudgetExhausted);
        if line.hidden {
            if pressed & (ADVANCE | HIDE) != 0 {
                self.state.line.as_mut().unwrap().hidden = false;
                self.show_message(host)?;
                return Ok(wait);
            }
            return Ok(None);
        }
        let mut button = 0;
        let mut focus = 0;
        if let Some(area) = frame(&self.state.scene)
            && let Some((path, _)) = self.state.scene.source(102)
        {
            let at = [input.pointer_x, input.pointer_y];
            if pressed & (ADVANCE | HIDE | LOG) != 0 {
                self.window.pressed.get_or_insert((pressed, at));
            }
            if !self.window.prepare(host, self.client, &self.pool, path)? {
                return Ok(wait);
            }
            focus = self.window.hit(self.client.0, area, at)?;
            if let Some((edge, at)) = self.window.pressed.take() {
                pressed = edge;
                if edge & buttons::MOUSE_LEFT != 0 {
                    button = self.window.hit(self.client.0, area, at)?;
                }
            }
        }
        let auto_at = line.auto_at;
        self.focus_message(host, focus)?;
        if pressed & HIDE != 0 || button == 80 {
            self.state.stop_reading()?;
            self.state.line.as_mut().unwrap().hidden = true;
            self.hide_message(host)?;
            return Ok(wait);
        }
        if pressed & LOG != 0 {
            button = 180;
        }
        if button != 0 {
            self.state
                .dialogue_button(button, now, self.config.canvas)?;
            if self.state.system.pending() {
                return self
                    .system_step(
                        host,
                        InputFrame {
                            buttons_down: input.buttons_down,
                            ..Default::default()
                        },
                    )
                    .map(Some);
            }
            return Ok(wait);
        }
        let manual = pressed & ADVANCE != 0;
        if manual
            || input.buttons_down & buttons::CTRL != 0
            || self.state.regs.int(":SkipFlg")? != 0
            || self.state.regs.int(":SuperSkipFlg")? != 0
            || self.state.regs.int(":AutoFlg")? != 0 && now >= auto_at
        {
            if manual {
                self.state.stop_reading()?;
            }
            let number = self.state.line.as_ref().and_then(|l| l.number);
            self.state.resume_dialogue()?;
            if self.state.line.is_none() {
                self.progress.mark(number);
            }
            self.focus_message(host, 0)?;
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_hit_testing_uses_local_coordinates_and_exact_labels() -> Result<()> {
        let mut map = RegionMap::new(1, [12, 6])?;
        map.fill(1, [2, 2, 4, 2], 150)?;
        map.fill(1, [3, 2, 1, 1], 0)?;
        let buttons = Buttons {
            map,
            bounds: [(150, [2, 2, 6, 4])].into(),
        };
        let window = Window {
            map: Some(("mask".into(), Stage::Ready(buttons))),
            ..Default::default()
        };
        let area = [8, 500, 24, 12];
        assert_eq!(window.hit(1, area, [12, 504])?, 150);
        assert_eq!(window.hit(1, area, [14, 504])?, 0);
        assert_eq!(window.hit(1, area, [20, 504])?, 0);
        assert_eq!(window.hit(1, area, [12, 499])?, 0);
        assert!(window.hit(2, area, [12, 504]).is_err());
        let mut scene = Scene::new([800, 600]);
        scene.message_modes = [1, 1, 255];
        scene.dialogue = Some([8, 500, 32, 512, 0, 0, 0, 0, 0, 0, 0, 0]);
        scene.picture(101, "focus".into(), "CG/focus.bmp".into(), [12, 6])?;
        let op = window.focus(&scene, 150).unwrap();
        assert_eq!(op["layer"]["rect"], json!([12., 504., 8., 4.]));
        Ok(())
    }

    #[test]
    fn window_name_and_body_use_separate_script_rectangles() -> Result<()> {
        let mut s = State::new("main.dat".into());
        s.scene.dialogue = Some([0, 450, 800, 600, 100, 490, 650, 560, 0, 0, 0, 0]);
        s.scene.name_window = Some([0, 0, 0, 0, 20, 452, 130, 478, 0, 0, 0, 0, 0, 0, 0, 0]);
        s.scene.message_modes = [1, 1, 192];
        s.scene
            .picture(100, "normal".into(), "CG/normal.bmp".into(), [800, 150])?;
        s.message = "hello".into();
        s.line = Some(Line {
            number: None,
            owner: 0,
            speaker: "Alice".into(),
            hidden: false,
            auto_at: 0,
        });
        let ops = line_ops(&s, [800, 600], false)?;
        assert_eq!(ops[0]["layer"]["rect"], json!([0, 450, 800, 150]));
        assert_eq!(ops[0]["layer"]["opacity"], 192);
        assert_eq!(ops[1]["layer"]["paint"]["glyphs"][0]["character"], "A");
        assert_eq!(ops[1]["layer"]["rect"], json!([20, 452, 110, 26]));
        assert_eq!(ops[2]["layer"]["paint"]["glyphs"][0]["character"], "h");
        assert_eq!(ops[2]["layer"]["rect"], json!([100, 490, 550, 70]));
        s.line.as_mut().unwrap().hidden = true;
        assert!(line_ops(&s, [800, 600], false)?.is_empty());
        Ok(())
    }
}

#[cfg(test)]
impl Window {
    pub(super) fn with_labels(size: [u32; 2], regions: &[(u32, [u32; 4])]) -> Result<Self> {
        let mut map = RegionMap::new(1, size)?;
        let mut bounds = std::collections::BTreeMap::new();
        for &(label, [x, y, w, h]) in regions {
            map.fill(1, [x, y, w, h].map(i64::from), label)?;
            bounds.insert(label, [x, y, x + w, y + h]);
        }
        Ok(Self {
            map: Some(("test".into(), Stage::Ready(Buttons { map, bounds }))),
            ..Default::default()
        })
    }
}
