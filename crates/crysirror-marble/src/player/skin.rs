// SPDX-License-Identifier: MPL-2.0
//! Marble's SYS_TW and SYS_CLICKW store the opacity plane below the pixels.
//! Marble65's buttons instead store it to the right. Only the native sheet
//! layout belongs here. Shared image workers own all pixel operations.
use super::interface::Action;
use super::*;
use crysirror_core::image_processing::{
    ImageCompositeLayer, ImageCompositeMath, ImageInput, ImageJob, ImageProcessState,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Skin {
    pub rect: [i32; 4],
    pub origin: [i32; 2],
    pub pitch: [i32; 2],
    pub cursor: [i32; 4],
    pub frames: u32,
    pub timing: u64,
    pub frame: u32,
    pub deferred: Option<VmYield>,
    object_job: Option<(String, ImageJob)>,
    objects: BTreeMap<String, String>,
    serial: u32,
    jobs: Vec<(&'static str, ImageJob)>,
    images: BTreeMap<&'static str, String>,
}
pub(super) struct Button {
    pub rect: [i32; 4],
    pub action: Action,
    sheet: &'static str,
    source: [i32; 2],
    size: [i32; 2],
}
pub(super) fn planes(
    h: &mut dyn HostServices,
    id: ClientId,
    path: &str,
    width: i32,
    height: i32,
    side: bool,
) -> Result<ImageJob> {
    ensure!(width > 0 && height > 0, "empty Marble image plane");
    let plane = |mask: bool| {
        let x = if mask && side { width } else { 0 };
        let y = if mask && !side { height } else { 0 };
        Box::new(ImageInput::Composite {
            base: Box::new(ImageInput::Solid {
                size: [width as u32, height as u32],
                color: [0; 4],
            }),
            layers: vec![ImageCompositeLayer {
                input: Box::new(ImageInput::Asset {
                    path: path.to_owned(),
                    size: if side {
                        [width as u32 * 2, height as u32]
                    } else {
                        [width as u32, height as u32 * 2]
                    },
                    fingerprint: None,
                }),
                source: [x, y, width, height],
                destination: [0, 0],
                clip: None,
                opacity: 255,
                math: ImageCompositeMath::Copy,
            }],
        })
    };
    let request = ImageInput::Raster {
        destination: plane(false),
        source: plane(true),
    };

    let effects =
        br#"[{"kind":"copy_channel","source_channel":0,"destination_channels":8,"invert":false}]"#;
    Ok(h.image_metadata(id)?
        .begin_process(request, effects.as_slice().into())?)
}
impl Skin {
    // 0042ced2 halves the object height. The bottom plane supplies
    // coverage. Keep paths in snapshots and share a publication across
    // repeated instances of the same live image.
    pub fn prepare_objects(
        &mut self,
        h: &mut dyn HostServices,
        id: ClientId,
        state: &State,
    ) -> Result<bool> {
        if let Some((name, job)) = &mut self.object_job {
            let image = match job.poll()? {
                ImageProcessState::Pending => return Ok(false),
                ImageProcessState::Failed(reason) => bail!("Marble object {name}: {reason}"),
                ImageProcessState::Ready(image) => image,
            };
            self.serial = self.serial.wrapping_add(1);
            let published = h.publish_image_resource(id, 0x300 + (self.serial % 512), image)?;
            self.objects
                .insert(name.clone(), published.path.relative().into());
            self.object_job = None;
        }
        for obj in &state.objects.visible {
            let name = &obj.image.name;
            if !self.objects.contains_key(name) {
                let [w, height] = obj.image.size;
                ensure!(height % 2 == 0, "invalid Marble object sheet height");
                self.object_job = Some((name.clone(), planes(h, id, name, w, height / 2, false)?));
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub fn object(&self, path: &str) -> Result<&str> {
        Ok(self
            .objects
            .get(path)
            .context("unprepared Marble object")?
            .as_str())
    }
    pub fn release_objects(
        &mut self,
        h: &mut dyn HostServices,
        id: ClientId,
        state: &State,
    ) -> Result<()> {
        for (_, path) in self.objects.extract_if(.., |name, _| {
            !state
                .objects
                .visible
                .iter()
                .any(|item| item.image.name == *name)
        }) {
            h.release_image_resource(id, &path)?;
        }
        Ok(())
    }

    pub fn active(&self) -> bool {
        self.images.contains_key("SYS_TW")
    }
    pub fn pending(&self) -> bool {
        !self.jobs.is_empty()
    }
    pub fn start(
        &mut self,
        config: &Script,
        h: &mut dyn HostServices,
        id: ClientId,
        profile: crate::Profile,
    ) -> Result<()> {
        let keys: BTreeMap<_, _> = config
            .lines
            .iter()
            .filter_map(|s| s.split_once(':'))
            .collect();
        let num = |key: &str, default: i32| {
            keys.get(key)
                .and_then(|x| x.trim().parse::<i32>().ok())
                .unwrap_or(default)
        };
        let fs = h.storage(id)?;
        if !fs.exists(&VfsPath::new(Mount::Asset, "gra/SYS_TW")?) {
            return Ok(());
        }
        let old = profile == crate::Profile::Marble64;
        self.rect = [
            num("TXW_OFS_X", 0),
            num("TXW_OFS_Y", 400),
            num("TXW_SIZE_X", 800),
            num("TXW_SIZE_Y", 200),
        ];
        self.origin = [num("TX_OFS_X", 32), num("TX_OFS_Y", 8)];
        self.pitch = [
            num("TX_PITCH_X", 12).clamp(5, 48),
            num("TX_PITCH_Y", 32).clamp(12, 96),
        ];
        self.cursor = [
            num("CLICK_WAIT_OFS_X", 640),
            num("CLICK_WAIT_OFS_Y", 540),
            num("CLICK_WAIT_SIZE_X", 24),
            num("CLICK_WAIT_SIZE_Y", 24),
        ];
        self.frames = num("CLICK_WAIT_PAT", 4).clamp(1, 64) as u32;
        self.timing = num("CLICK_WAIT_TIMING", 3).clamp(1, 100) as u64 * dialogue::TICK_MS;
        let [_, _, w, y] = self.rect;
        let [_, _, cw, ch] = self.cursor;
        ensure!(
            self.rect
                .iter()
                .chain(&self.cursor)
                .chain(&self.origin)
                .all(|n| (0..=1024).contains(n))
                && w > 0
                && y > 0
                && cw > 0
                && ch > 0,
            "invalid Marble window geometry"
        );
        for (i, (name, width, height, side)) in [
            ("SYS_TW", w, y, false),
            ("SYS_CLICKW", cw * self.frames as i32, ch, false),
            ("SYS_QBTN", 40, 450, true),
            ("SYS_QBTN2", 40, 84, true),
            ("SYS_AUTOBAR", 24, 170, true),
        ]
        .into_iter()
        .enumerate()
        {
            if old && i >= 2 {
                break;
            }
            let path = format!("gra/{name}");
            if !fs.exists(&VfsPath::new(Mount::Asset, &path)?) {
                continue;
            }
            self.jobs
                .push((name, planes(h, id, &path, width, height, side)?));
        }
        if old && fs.exists(&VfsPath::new(Mount::Asset, "gra/SYS_QBTN")?) {
            self.images.insert("SYS_QBTN", "gra/SYS_QBTN".into());
        }
        Ok(())
    }
    pub fn poll(&mut self, h: &mut dyn HostServices, id: ClientId) -> Result<bool> {
        while let Some((name, job)) = self.jobs.last_mut() {
            let result = match job.poll()? {
                ImageProcessState::Pending => return Ok(false),
                ImageProcessState::Failed(reason) => bail!("Marble {name}: {reason}"),
                ImageProcessState::Ready(img) => img,
            };
            let key = *name;
            let published = h.publish_image_resource(id, 0x200 + self.jobs.len() as u32, result)?;
            self.images.insert(key, published.path.relative().into());
            self.jobs.pop();
        }
        Ok(true)
    }
    pub fn buttons(&self, profile: crate::Profile) -> Vec<Button> {
        use Action::*;
        let [x, y, w, _] = self.rect;
        if profile == crate::Profile::Marble64 {
            // The neutral row is already painted on the message window.
            [
                (Settings, 712, 64, 0, 72),
                (Save, 720, 96, 72, 64),
                (Load, 720, 128, 136, 64),
                (Log, 708, 160, 200, 38),
                (Skip, 746, 160, 238, 38),
            ]
            .into_iter()
            .map(|(action, dx, dy, sx, width)| Button {
                action,
                rect: [x + dx, y + dy, width, 24],
                sheet: "SYS_QBTN",
                source: [sx, 0],
                size: [276, 72],
            })
            .collect()
        } else {
            let mut buttons = vec![Button {
                action: Hide,
                rect: [x + w - 44, y + 2, 40, 28],
                sheet: "SYS_QBTN2",
                source: [0, 0],
                size: [40, 84],
            }];
            for (i, action) in [QuickSave, QuickLoad, Skip, Log, Auto]
                .into_iter()
                .enumerate()
            {
                buttons.push(Button {
                    action,
                    rect: [x + w + 6, y + i as i32 * 30, 40, 30],
                    sheet: "SYS_QBTN",
                    source: [0, i as i32 * 30],
                    size: [40, 450],
                });
            }
            buttons
        }
    }
    pub fn window(&self) -> Option<serde_json::Value> {
        self.images
            .get("SYS_TW")
            .map(|asset| json!({"kind":"image","asset":asset}))
    }
    pub fn draw(&self, vm: &Player, ops: &mut Vec<serde_json::Value>) {
        if !self.active()
            || vm.state.hidden
            || vm.state.text.is_empty()
            || vm.state.vars.system[150] != 0
        {
            return;
        }
        let mut sprite = |id: u32,
                          sheet: &str,
                          rect: [i32; 4],
                          [sx, sy]: [i32; 2],
                          [w, h]: [i32; 2]| {
            if let Some(asset) = self.images.get(sheet) {
                let uv = [
                    sx as f32 / w as f32,
                    sy as f32 / h as f32,
                    (sx + rect[2]) as f32 / w as f32,
                    (sy + rect[3]) as f32 / h as f32,
                ];
                ops.push(json!({"op":"put","layer":{"id":id,"order":[id,id],"uv":uv,"rect":rect,"paint":{"kind":"image","asset":asset}}}));
            }
        };
        for (i, b) in self.buttons(vm.config.profile).iter().enumerate() {
            let active = match b.action {
                Action::Auto => vm.state.dialogue.auto != 0,
                Action::Skip => vm.state.dialogue.fast,
                _ => false,
            };
            let row = if active {
                2
            } else if vm.ui.hover == Some(b.action) {
                1
            } else {
                0
            };
            if vm.config.profile == crate::Profile::Marble64 && row == 0 {
                continue;
            }
            sprite(
                210 + i as u32,
                b.sheet,
                b.rect,
                [b.source[0], b.source[1] + row * b.size[1] / 3],
                b.size,
            );
        }
        if vm.state.click && vm.state.menu.is_none() {
            let [_, _, w, h] = self.cursor;
            sprite(
                218,
                "SYS_CLICKW",
                self.cursor,
                [self.frame as i32 * w, 0],
                [w * self.frames as i32, h],
            );
        }
        if vm.state.dialogue.auto != 0 && vm.config.profile == crate::Profile::Marble65 {
            sprite(219, "SYS_AUTOBAR", [772, 410, 24, 170], [0, 0], [24, 170]);
            let y = 429 + 8 * i32::from(vm.state.dialogue.auto - 1);
            ops.push(json!({"op":"put","layer":{"id":220,"order":[220,220],"rect":[777,y,14,5],"paint":{"kind":"solid","color":[0,255,255,255]}}}));
        }
    }
}
