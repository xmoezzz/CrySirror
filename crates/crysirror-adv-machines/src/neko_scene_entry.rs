// SPDX-License-Identifier: MPL-2.0
//! Per-image entry controllers. These run on the scene clock, independently
//! of the screen transition and of the pose/brightness animation program.
use super::*;
use std::collections::BTreeSet;

#[path = "neko_scene_entry_noise.rs"]
mod noise;
#[path = "neko_scene_entry_transform.rs"]
mod transform;
pub(super) use transform::Entry;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Entries {
    #[serde(rename = "fades")]
    effects: BTreeMap<i32, Entry>,
    #[serde(default)]
    maps: noise::Maps,
    blends: BTreeMap<i32, ScrollBlend>,
    // Layer changes which also affect the outgoing picture before submission.
    active: BTreeSet<i32>,
    retired: BTreeSet<i32>,
    // 4F83A6 rekeys +50 and +6C in place. A staged-only source must
    // not be promoted to the older list just because its ID changes.
    origins: BTreeMap<i32, i32>,
}

impl Entries {
    pub(super) fn valid(&self) -> bool {
        self.effects
            .iter()
            .all(|(&id, f)| (0..70000).contains(&id) && f.valid())
            && self
                .origins
                .iter()
                .all(|(id, &from)| self.active.contains(id) && slot(from).is_ok())
            && self
                .blends
                .keys()
                .chain(&self.active)
                .chain(&self.retired)
                .all(|&id| slot(id).is_ok())
    }

    pub(super) fn forget(&mut self, id: i32) {
        self.effects.remove(&id);
        self.blends.remove(&id);
        self.origins.remove(&id);
        self.active.remove(&id);
    }

    pub(super) fn clear(&mut self, bust: bool) {
        self.effects.retain(|&id, _| is_bust_slot(id) != bust);
        if !bust {
            self.blends.clear();
            self.active.clear();
            self.origins.clear();
        }
    }

    pub(super) fn advance(&mut self) -> bool {
        let dirty = !self.effects.is_empty();
        self.effects.retain(|_, f| {
            f.elapsed += 1;
            f.elapsed < f.duration
        });
        dirty
    }

    pub(super) fn set(&mut self, id: i32, entry: Option<Entry>) {
        self.effects.remove(&id);
        if let Some(entry) = entry {
            self.effects.insert(id, entry);
        }
    }

    pub(super) fn stage(&mut self, id: i32, entry: Option<Entry>) {
        self.origins.remove(&id);
        self.active.remove(&id);
        self.set(id, entry);
    }

    pub(super) fn sized(&mut self, id: i32, sp: &Sprite) {
        if let Some(e) = self.effects.get_mut(&id) {
            e.sized(sp);
        }
    }

    pub(super) fn portraits(&self) -> BTreeMap<i32, Entry> {
        self.effects
            .range(BUST..70000)
            .map(|(&id, e)| (id, e.clone()))
            .collect()
    }

    pub(super) fn draw_portraits(&self, layers: &mut Layers) {
        for (&id, e) in self.effects.range(BUST..70000) {
            if let Some(layer) = layers.get_mut(&(100002 + id as u32)) {
                e.apply(layer);
            }
        }
    }

    pub(super) fn blend(&mut self, id: i32, blend: ScrollBlend) {
        if !matches!(blend, ScrollBlend::Normal) {
            self.blends.insert(id, blend);
        }
    }

    // 4E7874 -> 4E9E81(true), 4F83A6. Clear the destination even if
    // the source is absent. The destination's entry state is newly set.
    pub(super) fn moved(&mut self, from: i32, to: i32, live: bool) {
        self.retired.extend([from, to]);
        let origin = if self.active.contains(&from) {
            self.origins.get(&from).copied()
        } else {
            Some(from)
        };
        let blend = self.blends.remove(&from);
        self.forget(from);
        if live {
            self.active.insert(to);
            if let Some(origin) = origin {
                self.origins.insert(to, origin);
            }
            if let Some(mode) = blend {
                self.blends.insert(to, mode);
            }
        }
    }

    fn alpha(&self, id: i32, alpha: u8) -> u8 {
        self.effects.get(&id).map_or(alpha, |f| f.alpha(alpha))
    }

    pub(super) fn draw_scene(&self, scene: &Scene, layers: &mut Layers, media: &media::Media) {
        // Outgoing layers already contain their captured alpha. Only the
        // incoming set follows live sprite clocks.
        if let Some(behind) = scene.neko_incoming_behind() {
            self.draw(layers, media, if behind { 400002 } else { 100002 });
        }
    }

    fn draw(&self, layers: &mut Layers, media: &media::Media, base: u32) {
        for (&id, effect) in &self.effects {
            if !is_bust_slot(id)
                && !media.contains(id)
                && let Some(layer) = layers.get_mut(&(base + id as u32))
                && let Some(alpha) = layer["paint"]["tint"][3].as_u64()
            {
                layer["paint"]["tint"][3] = json!(effect.alpha(alpha as u8));
                effect.apply(layer);
            }
        }
        for (&id, mode) in &self.blends {
            if !self.effects.contains_key(&id)
                && let Some(layer) = layers.get_mut(&(base + id as u32))
            {
                apply_color_blend(layer, matches!(mode, ScrollBlend::Subtract));
            }
        }
    }
}

impl Actions {
    // Scene 16 (4AAD25 / 4DF0C1), 23 (4DF6CD), 120 (4E1932) and
    // 130 (4E38A3) do signed multiplication before division. Selector
    // zero draws normally. 502787 and 5AEBA0 dispatch selector one to
    // a linear 0..256 in-effect. Image geometry uses the same clock.
    pub(in crate::neko) fn entry_ticks(selector: i32, ms: i32, fps: Option<u32>) -> Result<u32> {
        if selector == 0 {
            return Ok(0);
        }
        ensure!(
            selector == 1,
            "unsupported Neko layer entry effect {selector}"
        );
        let fps = fps
            .filter(|&n| n > 0)
            .context("Neko layer fade requires cfg/init.ini FPS")?;
        let ticks = ms
            .checked_mul(i32::try_from(fps)?)
            .context("Neko layer duration overflow")?
            / 1000;
        // 2017: 47211B. All 37 old constructors install vtable
        // 65E9A0 (420990), overriding the base timer 4208D0.
        // Both take the magnitude and promote zero to one frame.
        Ok(ticks.unsigned_abs().max(1))
    }

    pub(in crate::neko) fn start_entry(
        &mut self,
        id: i32,
        selector: i32,
        ms: i32,
        fps: Option<u32>,
    ) -> Result<()> {
        // Labels use their own text layout. Their geometric entry modes
        // require applying the transform to the rasterized text as a unit.
        Self::entry_ticks(selector, ms, fps)?;
        self.start_image_entry(id, selector, ms, fps, false)
    }

    pub(in crate::neko) fn image_entry_ticks(
        selector: i32,
        ms: i32,
        fps: Option<u32>,
        old: bool,
    ) -> Result<u32> {
        Ok(Entry::image(selector, ms, fps, old)?.map_or(0, |e| e.duration))
    }

    pub(in crate::neko) fn start_image_entry(
        &mut self,
        id: i32,
        selector: i32,
        ms: i32,
        fps: Option<u32>,
        old: bool,
    ) -> Result<()> {
        self.entries.set(id, Entry::image(selector, ms, fps, old)?);
        self.entries.origins.remove(&id);
        self.entries.active.insert(id);
        Ok(())
    }

    pub(super) fn entry_alpha(&self, id: i32, alpha: u8) -> u8 {
        self.entries.alpha(id, alpha)
    }

    pub(super) fn active(&self, id: i32) -> bool {
        self.entries.active.contains(&id)
    }

    pub(super) fn has_active(&self) -> bool {
        !self.entries.active.is_empty() || !self.entries.retired.is_empty()
    }

    pub(super) fn apply_active(&mut self, scene: &Scene, outgoing: &mut Layers, canvas: [u32; 2]) {
        for (id, from) in std::mem::take(&mut self.entries.origins) {
            if !outgoing.contains_key(&(100002 + from as u32)) {
                self.entries.active.remove(&id);
            }
        }
        for &id in &self.entries.retired {
            outgoing.remove(&(100002 + id as u32));
        }
        if self.entries.active.is_empty() {
            return;
        }
        let mut current = scene.layers(canvas);
        self.entries.draw(&mut current, &self.media, 100002);
        self.draw_sheets(scene, &mut current, 100002);
        for &id in &self.entries.active {
            let handle = 100002 + id as u32;
            if !self.media.contains(id)
                && let Some(layer) = current.remove(&handle)
            {
                outgoing.insert(handle, layer);
            }
        }
    }

    pub(super) fn release_active(&mut self) {
        self.entries.active.clear();
        self.entries.retired.clear();
        self.entries.origins.clear();
    }
}

impl ContextState {
    pub(crate) fn release_active(&mut self) {
        self.actions.release_active();
    }
}
