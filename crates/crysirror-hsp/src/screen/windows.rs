// SPDX-License-Identifier: MPL-2.0
//! Window IDs, drawing cursors and cell definitions belong to HSP.
//! The shared Canvas service owns all pixels, frozen copies and clipping.
use super::*;
#[path = "pixels.rs"]
mod pixels;
#[path = "view.rs"]
mod view;
#[derive(Serialize, Deserialize)]
struct Window {
    #[serde(default)]
    handle: i32,
    #[serde(default)]
    caption: String,
    #[serde(default)]
    view: view::View,
    overlay: bool,
    viewport: [i32; 2],
    origin: [i32; 2],
    wheel: i32,
    palette: Vec<[u8; 4]>,
    offscreen: bool,
    #[serde(default)]
    shader: Option<gp::shader::Shader>,
    #[serde(default)]
    material: Option<i32>,
    multiply: [u8; 3],
    screen: Screen,
    pos: [i32; 2],
    visible: bool,
    buffer: bool,
    order: i32,
    copy: [i32; 4],
    cell: [i32; 4],
}
impl Window {
    fn new(size: [i32; 2]) -> Self {
        Self {
            handle: 0,
            caption: String::new(),
            view: Default::default(),
            overlay: false,
            viewport: size,
            origin: [0; 2],
            wheel: 0,
            palette: vec![],
            offscreen: false,
            shader: None,
            material: None,
            multiply: [255; 3],
            screen: Screen::new(size),
            pos: [0, 0],
            visible: true,
            buffer: false,
            order: 0,
            copy: [0, 32, 32, 0],
            cell: [size[0], size[1], 0, 0],
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Bitmap {
    id: u32,
    size: [u32; 2],
    rgba: Vec<u8>,
}
#[derive(Serialize, Deserialize)]
pub struct Windows {
    #[serde(default)]
    serial: i32,
    uploads: BTreeMap<String, Bitmap>,
    overflow: bool,
    #[serde(skip)]
    job: Option<pixels::Job>,
    #[serde(skip)]
    retire: BTreeMap<String, i32>,
    entries: BTreeMap<i32, Window>,
    selected: i32,
    palette: Vec<[u8; 4]>,
    active: i32,
    z: i32,
    dish: bool,
    #[serde(default)]
    linear: bool,
    #[serde(skip)]
    batch: Vec<Value>,
}
impl Windows {
    pub fn new(size: [i32; 2]) -> Self {
        Self {
            serial: 0,
            job: None,
            retire: BTreeMap::new(),
            uploads: Default::default(),
            overflow: false,
            entries: BTreeMap::from([(0, Window::new(size))]),
            selected: 0,
            palette: (0..=255).map(|n| [n, n, n, 255]).collect(),
            active: 0,
            z: 0,
            dish: false,
            linear: false,
            batch: vec![],
        }
    }
    pub fn initialize(&mut self, dish: bool) -> Result<()> {
        self.dish = dish;
        let size = self.entries[&0].screen.size;
        self.create(0, size, 0, [0, 0], false)
    }
    fn create(
        &mut self,
        id: i32,
        size: [i32; 2],
        flags: i32,
        pos: [i32; 2],
        buffer: bool,
    ) -> Result<()> {
        ensure!(
            (0..=255).contains(&id) && size.iter().all(|n| (1..=8192).contains(n)),
            "bad HSP screen size or ID"
        );
        ensure!(
            flags & !(1 | 2 | 32 | 64) == 0 && (flags & 64 == 0 || (buffer && flags & 32 != 0)),
            "unsupported screen mode {flags}"
        );
        let pixels = |s: [i32; 2]| i64::from(s[0]) * i64::from(s[1]);
        ensure!(
            self.entries
                .iter()
                .filter(|(n, _)| **n != id)
                .map(|(_, w)| pixels(w.screen.size))
                .sum::<i64>()
                + pixels(size)
                <= 64 << 20,
            "screen storage limit"
        );
        if self
            .entries
            .get(&id)
            .is_some_and(|e| e.visible && !e.buffer && self.z > 0)
        {
            self.batch.push(json!({"op":"hide","layer":id+1}));
        }
        if self.entries.get(&id).is_some_and(|w| w.overlay) {
            self.batch.push(json!({"op":"hide","layer":id+257}));
        }
        self.selected = id;
        let mut w = Window::new(size);
        w.handle = self.reserve_handle()?;
        w.pos = pos;
        if flags & 1 != 0 {
            w.palette = self.palette.clone();
        }
        w.offscreen = buffer && flags & 32 != 0;
        w.visible = !buffer && flags & 2 == 0;
        w.buffer = buffer;
        self.z = self.z.saturating_add(1);
        w.order = self.z;
        w.screen.initialize(self.dish)?;
        self.batch
            .push(json!({"op":"create","id":id+1,"width":size[0],"height":size[1]}));
        self.entries.insert(id, w);
        if self.entries[&id].visible {
            self.active = id;
            self.present(id);
        }
        Ok(())
    }
    fn present(&mut self, id: i32) {
        let w = self.entries.get_mut(&id).unwrap();
        if !w.screen.controls.empty() {
            w.screen.controls.dirty = true;
        }
        if w.visible {
            self.batch.push(
                json!({"op":"present","id":id+1,"layer":id+1,"order":w.order.saturating_mul(2),"position":w.pos}),
            );
        }
    }
    // Use a separate canvas for the client area. gcopy, pget and bmpsave
    // continue to address the original bitmap even while it is scrolled.
    fn viewports(&mut self) {
        if self.batch.is_empty() {
            return;
        }
        for (&id, w) in &self.entries {
            if !w.visible || w.viewport == w.screen.size {
                continue;
            }
            let canvas = id + 513;
            let [width, height] = w.viewport;
            let [x, y] = w.origin;
            self.batch
                .push(json!({"op":"create","id":canvas,"width":width,"height":height}));
            self.batch.push(json!({"op":"transform_copy","source":id+1,"destination":canvas,"rect":[x,y,width,height],"matrix":[1,0,0,1,-x,-y],"opacity":255,"replace":true}));
            self.batch.push(json!({"op":"present","id":canvas,"layer":id+1,"order":w.order.saturating_mul(2),"position":w.pos}));
        }
    }
    fn viewport(&mut self, size: [i32; 2], origin: [i32; 2]) -> Result<()> {
        let id = self.selected;
        let w = self.entries.get_mut(&id).unwrap();
        for i in 0..2 {
            ensure!(
                (1..=w.screen.size[i]).contains(&size[i]),
                "invalid client dimensions"
            );
            w.origin[i] = origin[i].clamp(0, w.screen.size[i] - size[i]);
        }
        w.viewport = size;
        self.present(id);
        Ok(())
    }
    pub fn bind_shader(&mut self, id: i32, shader: gp::shader::Shader) -> Result<()> {
        let window = self
            .entries
            .get_mut(&self.selected)
            .context("missing shader buffer")?;
        window.material = Some(id);
        window.shader = Some(shader);
        Ok(())
    }
    pub fn screen_material(&self, id: i32) -> i32 {
        self.entries.get(&id).and_then(|w| w.material).unwrap_or(-1)
    }
    pub fn shader_mut(&mut self, id: i32) -> Option<&mut gp::shader::Shader> {
        self.entries
            .values_mut()
            .find(|w| w.material == Some(id))?
            .shader
            .as_mut()
    }
    pub fn wheel(&mut self) -> i32 {
        std::mem::take(&mut self.entries.get_mut(&self.selected).unwrap().wheel)
    }
    fn drain(&mut self, id: i32) -> Result<()> {
        let window = self.entries.get_mut(&id).context("unknown HSP screen")?;
        let view = window.view;
        let screen = &mut window.screen;
        if !screen.dirty {
            return Ok(());
        }
        let reset = screen.reset;
        if reset {
            self.batch
                .push(json!({"op":"clear","id":id+1,"color":[0,0,0,0]}));
            screen.reset = false;
        }
        for (index, mut op) in screen.pending.drain(..).enumerate() {
            if !reset || index > 0 {
                view.layer(screen.size, &mut op["layer"]);
            }
            if op["layer"]["paint"]["kind"] == "draw_instances" {
                let mut layer = op["layer"].take();
                let mut cmd = json!({"op":"draw_instances","id":id+1,"rect":layer["rect"].take(),"mesh":layer["paint"]["mesh"].take()});
                if let Some(t) = layer.get_mut("transform") {
                    cmd["transform"] = t.take();
                }
                self.batch.push(cmd);
            } else {
                self.batch
                    .push(json!({"op":"draw","id":id+1,"layer":op["layer"].take()}));
            }
        }
        screen.dirty = false;
        screen.published = screen.count;
        Ok(())
    }
    /// An input or instruction-budget yield is not a redraw boundary.
    /// Blits drain source and destination commands into the same ordered
    /// batch, so keep that batch together until the visible frame closes.
    pub fn flush_tick(&mut self, h: &mut dyn HostServices, client: ClientId) -> Result<()> {
        if self
            .entries
            .values()
            .any(|w| w.visible && !w.buffer && !w.screen.redraw)
        {
            ensure!(self.batch.len() <= 8192, "HSP canvas command limit");
            return Ok(());
        }
        self.flush(h, client)
    }
    pub fn flush(&mut self, h: &mut dyn HostServices, client: ClientId) -> Result<()> {
        if self.entries[&self.selected].screen.redraw {
            self.drain(self.selected)?;
        }
        self.overlays()?;
        self.viewports();
        if !self.batch.is_empty() {
            h.submit_engine(
                client,
                1,
                &serde_json::to_vec(&json!({"canvases":self.batch}))?,
            )?;
            self.batch.clear();
        }
        // Hand the generation over only after the batch commits. The host
        // retains it across canvas copies until the last reference disappears.
        for (path, src) in std::mem::take(&mut self.retire) {
            if self.entries.get(&src).is_some_and(|w| w.screen.dirty) {
                self.retire.insert(path, src);
            } else {
                h.release_image_resource(client, &path)?;
            }
        }
        Ok(())
    }
    pub fn detach(&mut self, h: &mut dyn HostServices, client: ClientId) -> Result<()> {
        self.batch.clear();
        for (&id, w) in &self.entries {
            if w.visible {
                self.batch.push(json!({"op":"hide","layer":id+1}));
            }
            if w.overlay {
                self.batch.push(json!({"op":"hide","layer":id+257}));
            }
        }
        if !self.batch.is_empty() {
            h.submit_engine(
                client,
                1,
                &serde_json::to_vec(&json!({"canvases":self.batch}))?,
            )?;
        }
        Ok(())
    }
    pub fn valid(&self, _initial: [i32; 2]) -> bool {
        !self.overflow
            && (0..=0xffffff0).contains(&self.serial)
            && self.uploads.len() <= 4096
            && self.uploads.values().map(|b| b.rgba.len()).sum::<usize>() <= 4 << 20
            && self.uploads.values().all(|b| {
                (256..512).contains(&b.id)
                    && b.size.iter().all(|n| (1..=8192).contains(n))
                    && b.rgba.len() == (b.size[0] * b.size[1] * 4) as usize
            })
            && self.palette.len() == 256
            && self.entries.contains_key(&0)
            && self.entries.contains_key(&self.selected)
            && self.entries.contains_key(&self.active)
            && self.z >= 0
            && self.entries.iter().all(|(i, w)| {
                (0..=255).contains(i)
                    && (w.handle == 0 || (0x60000002..0x80000000u32).contains(&(w.handle as u32)))
                    && w.caption.len() <= 8 << 20
                    && w.screen
                        .image
                        .as_deref()
                        .is_none_or(|path| asset("", path).as_deref().ok() == Some(path))
                    && w.screen.size.iter().all(|n| (1..=8192).contains(n))
                    && (0..2).all(|i| {
                        (1..=w.screen.size[i]).contains(&w.viewport[i])
                            && (0..=w.screen.size[i] - w.viewport[i]).contains(&w.origin[i])
                    })
                    && matches!(w.palette.len(), 0 | 256)
                    && w.screen.valid(w.screen.size)
                    && w.cell[..2].iter().all(|n| *n > 0)
                    && w.pos.iter().all(|n| (-65536..=65536).contains(n))
            })
    }
    pub fn busy(&self) -> bool {
        !self.retire.is_empty()
            || !self.batch.is_empty()
            || self.entries.values().any(|w| w.screen.busy())
    }
    fn reserve_handle(&mut self) -> Result<i32> {
        // Keep object tokens separate from addresses. Even/odd pairs
        // designate a client window and its drawing context respectively.
        ensure!((0..0xffffff0).contains(&self.serial), "guest handle limit");
        self.serial += 1;
        Ok(0x60000000 + self.serial * 2)
    }
    pub fn handle(&self, kind: i32) -> i32 {
        let w = &self.entries[&if self.dish { 0 } else { self.selected }];
        match kind {
            3 if w.buffer => 0,
            3 => w.handle,
            4 => 0x60000000,
            5 => w.handle + 1,
            _ => unreachable!(),
        }
    }
    pub fn child_handle(&mut self, id: i32) -> Result<i32> {
        let handle = self.current().controls.child(id)?;
        if *handle == 0 {
            let h = self.reserve_handle()?;
            *self.current().controls.child(id)? = h;
            Ok(h)
        } else {
            Ok(*handle)
        }
    }
    pub fn control_property(&mut self, h: u32, name: &str, value: Option<&V>) -> Result<Option<V>> {
        for w in self.entries.values_mut() {
            if let Some(result) = w.screen.controls.control_property(h, name, value)? {
                return Ok(result);
            }
        }
        bail!("expired Automation control")
    }
    pub fn caption(&mut self, text: String) {
        self.entries
            .get_mut(&if self.dish { 0 } else { self.selected })
            .unwrap()
            .caption = text;
    }
    pub fn message(
        &mut self,
        handle: i64,
        msg: i32,
        wparam: i32,
        lparam: &V,
    ) -> Result<(i32, Option<String>, Option<super::Event>)> {
        let handle = i32::try_from(handle)?;
        ensure!(handle > 0x60000000, "invalid guest window");
        for window in self.entries.values_mut() {
            if window.handle == handle && !window.buffer {
                let text = &mut window.caption;
                return Ok(match msg {
                    0x0c => {
                        *text = string(std::slice::from_ref(lparam), 0)?;
                        (1, Some(text.clone()), None)
                    }
                    0x0d | 0x0e => (0, Some(text.clone()), None),
                    _ => bail!("unsupported window message {msg:#x}"),
                });
            }
            if let Some(reply) = window
                .screen
                .controls
                .message(handle, msg, wparam, lparam)?
            {
                return Ok(reply);
            }
        }
        bail!("unknown guest window")
    }
    pub fn current(&mut self) -> &mut super::Screen {
        &mut self.entries.get_mut(&self.selected).unwrap().screen
    }
    pub fn overlay_dirty(&self) -> bool {
        self.entries.values().any(|w| w.screen.controls.dirty)
    }
    pub fn editor(&mut self) -> Option<&mut super::controls::Controls> {
        let w = self.entries.get_mut(&self.active)?;
        w.visible.then_some(&mut w.screen.controls)
    }
    pub fn edit_rect(&self) -> Option<[i32; 4]> {
        let w = self.entries.get(&self.active)?;
        if !w.visible {
            return None;
        }
        let [x, y, width, height] = w.screen.controls.edit_rect()?;
        Some([x + w.pos[0], y + w.pos[1], width, height])
    }
    pub fn input(&mut self, mut f: InputFrame) -> Option<Event> {
        if f.buttons_pressed & buttons::MOUSE_LEFT != 0 {
            self.active = *self
                .entries
                .iter()
                .filter(|(_, w)| {
                    w.visible
                        && (0..w.viewport[0]).contains(&f.pointer_x.saturating_sub(w.pos[0]))
                        && (0..w.viewport[1]).contains(&f.pointer_y.saturating_sub(w.pos[1]))
                })
                .max_by_key(|(_, w)| w.order)?
                .0;
        }
        let w = self.entries.get_mut(&self.active)?;
        if !w.visible {
            return None;
        }
        match f.buttons_pressed & (buttons::WHEEL_UP | buttons::WHEEL_DOWN) {
            buttons::WHEEL_UP => w.wheel = 120,
            buttons::WHEEL_DOWN => w.wheel = -120,
            _ => {}
        }
        f.pointer_x = f.pointer_x.saturating_sub(w.pos[0]);
        f.pointer_y = f.pointer_y.saturating_sub(w.pos[1]);
        [f.pointer_x, f.pointer_y] = w.view.mouse(w.screen.size, [f.pointer_x, f.pointer_y]);
        w.screen.controls.input(f)
    }
    fn overlays(&mut self) -> Result<()> {
        for (&id, w) in &mut self.entries {
            let c = &mut w.screen.controls;
            if !c.dirty {
                continue;
            }
            let canvas = id + 257;
            if w.overlay {
                self.batch.push(json!({"op":"hide","layer":canvas}));
                w.overlay = false;
            }
            if !w.visible || c.empty() {
                c.dirty = false;
                continue;
            }
            let [width, height] = w.viewport;
            self.batch
                .push(json!({"op":"create","id":canvas,"width":width,"height":height}));
            // A new Canvas starts opaque black. Only controls may occlude
            // the drawing surface below this window.
            self.batch
                .push(json!({"op":"clear","id":canvas,"color":[0,0,0,0]}));
            c.paint(&mut self.batch, canvas)?;
            self.batch.push(json!({"op":"present","id":canvas,"layer":canvas,"order":w.order.saturating_mul(2).saturating_add(1),"position":w.pos}));
            w.overlay = true;
        }
        Ok(())
    }
    pub fn mouse(&self, f: InputFrame) -> [i32; 2] {
        self.client_mouse(self.selected, f)
    }
    pub fn client_mouse(&self, window: i32, f: InputFrame) -> [i32; 2] {
        let w = &self.entries[&window];
        let p = w.pos;
        w.view.mouse(
            w.screen.size,
            [
                f.pointer_x.saturating_sub(p[0]),
                f.pointer_y.saturating_sub(p[1]),
            ],
        )
    }
    pub fn info(&self, k: i32, f: InputFrame) -> Result<i32> {
        let w = &self.entries[&self.selected];
        Ok(match k {
            2 => self.active,
            3 => self.selected,
            4 | 5 => w.pos[k as usize - 4],
            6 | 7 => w.pos[k as usize - 6] + w.viewport[k as usize - 6],
            8 | 9 => w.origin[k as usize - 8],
            10..=13 => w.viewport[k as usize % 2],
            20 | 21 => self.primary_size()[(k - 20) as usize],
            25 => (1..256)
                .find(|n| !self.entries.contains_key(n))
                .unwrap_or(-1),
            _ => w.screen.info(k, f)?,
        })
    }
    pub fn dish_clear(&mut self, mode: i32, color: i32) -> Result<()> {
        ensure!((0..=1).contains(&mode), "unsupported Dish clear mode");
        self.entries
            .get_mut(&self.selected)
            .unwrap()
            .screen
            .clear_color = (mode == 1).then_some(color);
        Ok(())
    }
    pub fn cell_size(&self, id: i32) -> Result<[i32; 2]> {
        let [x, y, _, _] = self.entries.get(&id).context("missing map buffer")?.cell;
        Ok([x, y])
    }
    pub fn map_cells(&mut self, id: i32, mode: i32, items: Vec<[i32; 3]>) -> Result<()> {
        ensure!(matches!(mode >> 8, 0..=6), "unsupported map blend");
        let dst = self.selected;
        let saved = self.entries[&dst].copy;
        self.entries.get_mut(&dst).unwrap().copy = [mode >> 8, saved[1], saved[2], mode & 255];
        let result = self.cells(id, items);
        self.entries.get_mut(&dst).unwrap().copy = saved;
        result.map(|_| ())
    }
    pub fn cells(&mut self, src: i32, items: Vec<[i32; 3]>) -> Result<i32> {
        let id = self.selected;
        let saved = self.entries[&id].screen.pos;
        let mut count = 0;
        for [x, y, tile] in items {
            if tile < 0 {
                continue;
            }
            self.entries.get_mut(&id).unwrap().screen.pos = [x, y];
            self.blit(0x3e, &[V::I(src), V::I(tile)])?;
            count += 1;
        }
        self.entries.get_mut(&id).unwrap().screen.pos = saved;
        Ok(count)
    }
    pub fn draw(&mut self, k: i32, v: &[V], root: &str) -> Result<()> {
        let a = |i, d| arg(v, i, d);
        let id = self.selected;
        ensure!(self.batch.len() < 8192, "HSP canvas command limit");
        if k == 0x1b && self.dish && a(0, 1) == 0 {
            self.linear = false;
        }
        match k {
            0xf if self.dish && a(1, 0) & 16 != 0 => {
                let w = self.entries.get_mut(&id).unwrap();
                let [mode, _, _, alpha] = w.copy;
                let start = w.screen.pending.len();
                w.screen.draw(k, v, root)?;
                for op in &mut w.screen.pending[start..] {
                    if matches!(mode, 3..=6) {
                        op["layer"]["opacity"] = json!(alpha.min(255));
                    }
                    if matches!(mode, 5 | 6) {
                        op["layer"]["blend"] = json!(if mode == 5 { "add" } else { "subtract" });
                    }
                }
            }
            0x4f if self.dish => {
                self.drain(id)?;
                let w = self.entries.get_mut(&id).unwrap();
                w.view.set(v, w.screen.size)?;
            }
            0x13 if self.dish => {
                let w = self.entries.get_mut(&id).unwrap();
                w.view = Default::default();
                w.screen.draw(k, v, root)?;
            }
            0x3f if self.dish => self.linear = matches!(a(0, 0), 1 | 2),
            0x19 => {
                let w = self.entries.get_mut(&id).unwrap();
                w.screen.rgb = *w
                    .palette
                    .get(a(0, 0) as usize)
                    .context("palcolor requires an indexed window and valid palette entry")?;
            }
            0x1a => {
                let w = self.entries.get_mut(&id).unwrap();
                if !w.palette.is_empty() {
                    let n = a(0, 0);
                    if n >= 0 {
                        *self
                            .palette
                            .get_mut(n as usize)
                            .context("invalid palette index")? =
                            [a(1, 0) as u8, a(2, 0) as u8, a(3, 0) as u8, 255];
                    }
                    if a(4, 0) != 0 {
                        w.palette.clone_from(&self.palette);
                    }
                }
            }
            0x5d if self.dish => {
                self.entries.get_mut(&id).unwrap().multiply =
                    std::array::from_fn(|i| a(i, 255) as u8)
            }
            0x22 => {
                self.entries.get_mut(&id).unwrap().screen.rgb =
                    pixels::hsv(a(0, 0), a(1, 0), a(2, 0))
            }
            0x29..=0x2b => {
                self.drain(id)?;
                let size = [a(1, 640), a(2, 480)];
                let view = [a(6, size[0]), a(7, size[1])];
                self.create(
                    a(0, 0),
                    size,
                    a(3, 0),
                    [a(4, 0).max(0), a(5, 0).max(0)],
                    k == 0x29,
                )?;
                if k != 0x29 && view != size {
                    self.viewport(view, [0; 2])?;
                }
            }
            0x2e => self.viewport(self.entries[&id].viewport, [a(0, 0), a(1, 0)])?,
            0x1c => {
                let w = self.entries.get_mut(&id).unwrap();
                let mut view = w.viewport;
                for i in 0..2 {
                    let n = a(i, -1);
                    if n > 0 {
                        ensure!(n <= 8192, "window size limit");
                        view[i] = n;
                    }
                    let x = a(i + 2, -1);
                    if x >= 0 {
                        ensure!(x <= 65536, "bad window position");
                        w.pos[i] = x;
                    }
                }
                let origin = w.origin;
                self.viewport(view, origin)?;
            }
            0x1d => {
                self.drain(id)?;
                let n = a(0, 0);
                let mode = a(1, 0);
                let w = self.entries.get_mut(&n).context("gsel screen not found")?;
                self.selected = n;
                match mode {
                    0 => {}
                    -1 => {
                        if w.visible {
                            self.batch.push(json!({"op":"hide","layer":n+1}));
                            w.visible = false;
                            w.screen.controls.dirty = true;
                        }
                        if self.active == n {
                            self.active = self
                                .entries
                                .iter()
                                .filter(|(_, w)| w.visible)
                                .max_by_key(|(_, w)| w.order)
                                .map_or(0, |(&id, _)| id);
                        }
                    }
                    1 | 2 if !w.buffer => {
                        self.z = self.z.saturating_add(1);
                        w.order = self.z;
                        w.visible = true;
                        self.active = n;
                        self.present(n);
                    }
                    _ => bail!("unsupported HSP selection mode {mode}"),
                }
            }
            0x20 => {
                let mode = a(0, 0);
                ensure!(
                    matches!(mode, 0 | 1 | 3 | 5 | 6) || (self.dish && matches!(mode, 2 | 4)),
                    "unsupported HSP gmode {mode}"
                );
                self.entries.get_mut(&id).unwrap().copy = [
                    mode,
                    a(1, 32),
                    a(2, 32),
                    a(3, 0).clamp(0, if self.dish { 255 } else { 256 }),
                ];
            }
            0x3d => {
                let w = self.entries.get_mut(&a(0, 1)).context("celdiv source")?;
                let [sx, sy] = w.screen.size;
                let cell = |v: i32, full| if v == 0 { full } else { v };
                let (x, y) = (cell(a(1, 0), sx), cell(a(2, 0), sy));
                ensure!(
                    (1..=sx).contains(&x) && (1..=sy).contains(&y),
                    "invalid HSP cell dimensions"
                );
                w.cell = [x, y, a(3, 0), a(4, 0)];
            }
            0x1e | 0x1f | 0x36 | 0x3e => self.blit(k, v)?,
            0x35 => {
                let w = self.entries.get_mut(&id).unwrap();
                let (width, height) = (a(3, w.copy[1]), a(4, w.copy[2]));
                ensure!(width > 0 && height > 0, "bad rotated rectangle");
                let s = &mut w.screen;
                s.layer(
                    [
                        a(0, 0).saturating_sub(width / 2),
                        a(1, 0).saturating_sub(height / 2),
                        width,
                        height,
                    ],
                    json!({"kind":"solid","color":s.rgb}),
                )?;
                s.pending.last_mut().unwrap()["layer"]["transform"] = json!({"rotate":v.get(2).map_or(0.,V::float),"pivot_x":width/2,"pivot_y":height/2});
            }
            _ => self.entries.get_mut(&id).unwrap().screen.draw(k, v, root)?,
        }
        Ok(())
    }
    pub fn take_uploads(&mut self, old: &mut Self) {
        self.uploads = std::mem::take(&mut old.uploads);
        self.overflow = old.overflow;
        self.retire = std::mem::take(&mut old.retire);
    }
    pub fn visit_uploads(&self, visit: &mut dyn FnMut(&str)) {
        for name in self.uploads.keys() {
            visit(name);
        }
    }
    pub fn rebuild(
        &self,
        h: &mut dyn HostServices,
        client: ClientId,
    ) -> crysirror_core::Result<()> {
        for (name, b) in &self.uploads {
            let path = h.upload_rgba(client, b.id, b.size[0], b.size[1], &b.rgba)?;
            if path.relative() != name {
                return Err(Error::CorruptSnapshot);
            }
        }
        Ok(())
    }
    pub fn square(&mut self, source: i32, [x, y, u, v]: [[i32; 4]; 4]) -> Result<()> {
        use crysirror_scene::projected_mesh::{MeshFrame, MeshImage, MeshProgram, Part, Vertex};
        let (image, [w, h]) = if source >= 0 {
            let src = &self
                .entries
                .get(&source)
                .context("missing gsquare buffer")?
                .screen;
            (
                Some(
                    src.image
                        .clone()
                        .context("gsquare requires an immutable source image")?,
                ),
                src.size,
            )
        } else {
            (None, [1, 1])
        };
        let dst = &self.entries[&self.selected];
        let [width, height] = dst.screen.size;
        let [mode, _, _, rate] = dst.copy;
        let opacity = if matches!(mode, 3..=6) {
            rate as f32 / if self.dish { 255. } else { 256. }
        } else {
            1.
        };
        let vertices = (0..4)
            .map(|i| {
                let (rgb, uv) = if source < 0 {
                    (
                        [16, 8, 0].map(|s| ((u[i] >> s) & 255) as f32 / 255.),
                        [0., 0.],
                    )
                } else {
                    ([1.; 3], [u[i] as f32 / w as f32, v[i] as f32 / h as f32])
                };
                Vertex {
                    position: [x[i] as f32, y[i] as f32, 0., 1.],
                    uv,
                    color: [1.; 4],
                    varyings: vec![[rgb[0], rgb[1], rgb[2], opacity], [uv[0], uv[1], 0., 0.]],
                }
            })
            .collect();
        let program = if let Some(shader) =
            self.entries.get(&source).and_then(|s| s.shader.as_ref())
        {
            shader.program(MeshImage {
                asset: image,
                linear: self.linear,
                repeat: false,
            })
        } else {
            MeshProgram{
            glsl:"uniform sampler2D tex; varying vec4 rgba; varying vec4 coords; void main(){gl_FragColor=texture2D(tex,coords.xy)*rgba;}".into(),
            varyings:vec!["rgba".into(),"coords".into()],params:vec![],
            images:vec![MeshImage{asset:image,linear:self.linear,repeat:false}]
        }
        };
        let part = Part {
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: None,
            blend: match mode {
                5 => Some(crysirror_scene::layer::Blend::Add),
                6 => Some(crysirror_scene::layer::Blend::Subtract),
                _ => None,
            },
            add: [0.; 3],
            linear: self.linear,
            program: Some(program),
            depth_test: false,
            depth_write: false,
        };
        let frame = MeshFrame {
            size: [width as f32, height as f32],
            parts: vec![part],
        };
        frame.validate()?;
        self.current().layer(
            [0, 0, width, height],
            json!({"kind":"projected_mesh","frame":frame}),
        )
    }
    pub fn bitmap(
        &mut self,
        h: &mut command::Host,
        id: i32,
        mode: i32,
        var: usize,
        cells: &[V],
    ) -> Result<i32> {
        let dst = self.entries.get_mut(&id).context("unknown bitmap buffer")?;
        let [w, height] = dst.screen.size;
        let pixels = cells
            .get(..(w * height) as usize)
            .context("short celbitmap array")?;
        ensure!(
            pixels.iter().all(|v| matches!(v, V::I(_))),
            "celbitmap expects integer array"
        );
        if !dst.offscreen {
            return Ok(-1);
        }
        match mode {
            0 | 1 => {}
            16 | 17 => {
                // The named texture sets the extent. GetSurface reads
                // the currently selected draw target in both modes.
                self.read_bitmap(h, var, [w as u32, height as u32])?;
                return Ok(0);
            }
            _ if mode & 0x1000 != 0 => bail!("unsupported celbitmap star mode"),
            _ => return Ok(-2),
        }
        let rgba: Vec<_> = pixels
            .iter()
            .flat_map(|v| {
                let mut bytes = v.int().to_le_bytes();
                if mode == 0 {
                    bytes.swap(0, 2);
                }
                bytes
            })
            .collect();
        let path =
            h.h.upload_rgba(h.id, 0x100 + id as u32, w as u32, height as u32, &rgba)?;
        // Each immutable generation can still be referenced by frozen
        // copies after the buffer is overwritten.
        if !self.overflow && !self.uploads.contains_key(path.relative()) {
            if self.uploads.len() >= 4096
                || self.uploads.values().map(|u| u.rgba.len()).sum::<usize>() + rgba.len() > 4 << 20
            {
                self.overflow = true;
                self.uploads.clear();
            } else {
                self.uploads.insert(
                    path.relative().to_owned(),
                    Bitmap {
                        id: 0x100 + id as u32,
                        size: [w as u32, height as u32],
                        rgba,
                    },
                );
            }
        }
        let s = &mut dst.screen;
        s.pending.clear();
        s.reset = true;
        s.count = 0;
        s.content_bytes = 0;
        s.layer(
            [0, 0, w, height],
            json!({"kind":"image","asset":path.relative(),"tint":[255,255,255,255]}),
        )?;
        s.image = Some(path.relative().to_owned());
        self.drain(id)?;
        Ok(0)
    }
    pub fn sprite(
        &mut self,
        source: i32,
        rect: [i32; 4],
        pos: [i32; 2],
        zoom: [i32; 2],
        angle: f64,
        effect: i32,
    ) -> Result<()> {
        let mode = effect >> 8;
        let opacity = if matches!(mode, 3..=6) {
            effect & 255
        } else {
            255
        };
        ensure!(
            (1..256).contains(&source) && self.batch.len() < 8192,
            "invalid sprite source or batch"
        );
        let id = self.selected;
        self.drain(source)?;
        self.drain(id)?;
        if zoom.contains(&0) {
            return Ok(());
        }
        let [zx, zy] = zoom.map(|n| n as f64 / 65536.);
        let (sin, cos) = angle.sin_cos();
        let (a, b, c, d) = (cos * zx, sin * zx, -sin * zy, cos * zy);
        let [x, y, w, h] = rect.map(f64::from);
        let (cx, cy) = (w * 0.5, h * 0.5);
        let tx = pos[0] as f64 + cx - a * (x + cx) - c * (y + cy);
        let ty = pos[1] as f64 + cy - b * (x + cx) - d * (y + cy);
        let w = &self.entries[&id];
        let matrix = w.view.copy(w.screen.size, [a, b, c, d, tx, ty]);
        let mut copy = json!({"op":"transform_copy","source":source+1,"destination":id+1,"rect":rect,"matrix":matrix,"opacity":opacity,"replace":false});
        if matrix != [a, b, c, d, tx, ty] || mode >= 2 || zoom != [65536; 2] || angle != 0. {
            self.sample(&mut copy, mode, self.linear);
        }
        self.entries.get_mut(&id).unwrap().screen.image = None;
        self.batch.push(copy);
        Ok(())
    }
    fn sample(&self, copy: &mut Value, mode: i32, linear: bool) {
        copy["op"] = json!("sample_copy");
        copy["linear"] = json!(linear);
        copy["blend"] = match mode {
            // Dish targets store encoded bytes in UNORM render targets.
            // The default linear source-over would brighten partial copies.
            2..=4 if self.dish => json!({"stored_byte":{"mode":"alpha_over255"}}),
            5 => json!("add"),
            6 => json!("subtract"),
            _ => json!("normal"),
        };
    }
    fn blit(&mut self, k: i32, v: &[V]) -> Result<()> {
        let id = self.selected;
        let a = |i, d| arg(v, i, d);
        let f = |i: usize, d| {
            v.get(i)
                .filter(|v| !matches!(v, V::Omitted))
                .map_or(d, V::float)
        };
        let src = match k {
            0x1f => a(2, 0),
            0x3e => a(0, 1),
            _ => a(0, 0),
        };
        self.drain(src)?;
        self.drain(id)?;
        let source = &self.entries[&src];
        let dst = &self.entries[&id];
        let [mode, gw, gh, alpha] = dst.copy;
        let [x, y] = dst.screen.pos;
        let (mut sx, mut sy, mut sw, mut sh) = (a(1, 0), a(2, 0), gw, gh);
        let (mut zx, mut zy, mut angle) = (1., 1., 0.);
        let (mut ox, mut oy) = (0., 0.);
        match k {
            0x1e => {
                sw = a(3, gw);
                sh = a(4, gh);
            }
            0x1f => {
                sx = a(3, 0);
                sy = a(4, 0);
                sw = a(5, gw);
                sh = a(6, gh);
                zx = a(0, dst.screen.size[0]) as f64 / sw as f64;
                zy = a(1, dst.screen.size[1]) as f64 / sh as f64;
                ensure!(matches!(a(7, 0), 0 | 1), "unsupported gzoom interpolation");
            }
            0x36 => {
                angle = f(3, 0.);
                zx = a(4, gw) as f64 / gw as f64;
                zy = a(5, gh) as f64 / gh as f64;
                ox = gw as f64 / 2.;
                oy = gh as f64 / 2.;
            }
            0x3e => {
                let [cw, ch, cx, cy] = source.cell;
                let cols = source.screen.size[0] / cw;
                let index = a(1, 0);
                ensure!(cols > 0 && index >= 0, "invalid celput cell");
                let height = source.screen.size[1];
                if self.dish && index / cols > (height - 1) / ch {
                    // Bmscr::CelPut skips rows past the bottom without advancing cx.
                    return Ok(());
                }
                ensure!(
                    self.dish || index / cols < height / ch,
                    "celput cell outside image"
                );
                sx = index % cols * cw;
                sy = index / cols * ch;
                sw = cw;
                sh = ch.min(height - sy);
                ox = cx as f64;
                oy = cy as f64;
                zx = f(2, 1.);
                zy = f(3, 1.);
                angle = f(4, 0.);
            }
            _ => unreachable!(),
        }
        ensure!(
            sw > 0
                && sh > 0
                && (0.00001..=8192.).contains(&zx.abs())
                && (0.00001..=8192.).contains(&zy.abs()),
            "bad HSP copy extent"
        );
        let (sin, cos) = angle.sin_cos();
        let (a, b, c, d) = (zx * cos, zx * sin, -zy * sin, zy * cos);
        let (x0, y0) = (sx as f64 + ox, sy as f64 + oy);
        let matrix = [
            a,
            b,
            c,
            d,
            x as f64 - a * x0 - c * y0,
            y as f64 - b * x0 - d * y0,
        ];
        let opacity = if matches!(mode, 3..=6) {
            if self.dish {
                alpha.min(255)
            } else {
                (alpha * 255 + 128) / 256
            }
        } else {
            255
        };
        if source.shader.is_some() {
            let u = [sx, sx + sw, sx + sw, sx];
            let v = [sy, sy, sy + sh, sy + sh];
            let px = std::array::from_fn(|i| {
                (matrix[0] * f64::from(u[i]) + matrix[2] * f64::from(v[i]) + matrix[4]).round()
                    as i32
            });
            let py = std::array::from_fn(|i| {
                (matrix[1] * f64::from(u[i]) + matrix[3] * f64::from(v[i]) + matrix[5]).round()
                    as i32
            });
            self.square(src, [px, py, u, v])?;
            if k == 0x3e {
                self.current().pos[0] = x.saturating_add((sw as f64 * zx) as i32);
            }
            return Ok(());
        }
        let multiply = dst.multiply;
        let mut source = src + 1;
        if multiply != [255; 3] {
            // Filter a frozen copy. Tinting the destination would also
            // recolor pixels behind translucent source texels.
            let [width, height] = self.entries[&src].screen.size;
            let rect = [sx, sy, sw, sh];
            self.batch
                .push(json!({"op":"create","id":769,"width":width,"height":height}));
            self.batch.push(json!({"op":"copy","source":source,"destination":769,"rect":rect,"position":[sx,sy],"opacity":255,"replace":true}));
            self.batch.push(json!({"op":"filter","id":769,"rect":rect,"filter":{"multiply":multiply.map(|c|f32::from(c)/255.)}}));
            source = 769;
        }
        let w = &self.entries[&id];
        let projected = w.view.copy(w.screen.size, matrix);
        let changed = projected != matrix;
        let mut copy = json!({"op":"transform_copy","source":source,"destination":id+1,"rect":[sx,sy,sw,sh],"matrix":projected,"opacity":opacity,"replace":mode==0&&angle==0.&&!changed});
        if changed
            || mode >= 5
            || (self.dish && (matches!(mode, 2..=4) || zx != 1. || zy != 1. || angle != 0.))
            || (k == 0x1f && arg(v, 7, 0) == 1)
        {
            self.sample(
                &mut copy,
                mode,
                if self.dish {
                    self.linear
                } else {
                    k == 0x1f && arg(v, 7, 0) == 1
                },
            );
        }
        self.entries.get_mut(&id).unwrap().screen.image = None;
        self.batch.push(copy);
        if k == 0x3e {
            self.entries.get_mut(&id).unwrap().screen.pos[0] =
                x.saturating_add((sw as f64 * zx) as i32);
        }
        Ok(())
    }
}

impl Windows {
    pub fn primary_size(&self) -> [i32; 2] {
        self.entries[&0].screen.size
    }
    pub fn reset_buffers(&mut self) {
        for (&id, w) in &self.entries {
            if id == 0 {
                continue;
            }
            if w.visible && !w.buffer {
                self.batch.push(json!({"op":"hide","layer":id+1}));
            }
            if w.overlay {
                self.batch.push(json!({"op":"hide","layer":id+257}));
            }
        }
        self.entries.retain(|&id, _| id == 0);
        self.selected = 0;
        self.active = 0;
    }
}

impl Windows {
    pub fn centered_cell(
        &mut self,
        source: i32,
        cell: i32,
        center: [i32; 2],
        scale: [f32; 2],
        angle: f32,
        blend: [i32; 2],
    ) -> Result<()> {
        let src = self
            .entries
            .get(&source)
            .context("missing material source")?;
        let [w, h, _, _] = src.cell;
        let cols = src.screen.size[0] / w;
        ensure!(
            cell >= 0 && cell < cols * (src.screen.size[1] / h),
            "material cell bounds"
        );
        let mode = match blend[0] {
            2 => 1,
            m @ (0 | 1 | 3..=6) => m,
            _ => bail!("unavailable material blend"),
        };
        self.current().pos = center;
        self.sprite(
            source,
            [cell % cols * w, cell / cols * h, w, h],
            [
                center[0].saturating_sub(w / 2),
                center[1].saturating_sub(h / 2),
            ],
            scale.map(|s| (s * 65536.) as i32),
            angle.into(),
            (mode << 8) | blend[1].clamp(0, 255),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_has_no_opaque_background_and_detaches_on_clear() -> Result<()> {
        let mut windows = Windows::new([320, 240]);
        windows.initialize(false)?;
        windows
            .current()
            .add_control(Kind::Button(1, false), "Button".into(), 0, 0)?;
        windows.overlays()?;
        let overlay = windows
            .batch
            .iter()
            .position(|v| v["op"] == "create" && v["id"] == 257)
            .unwrap();
        assert_eq!(
            windows.batch[overlay + 1],
            json!({"op":"clear","id":257,"color":[0,0,0,0]})
        );
        windows.batch.clear();
        windows.current().clear(0)?;
        windows.overlays()?;
        assert_eq!(windows.batch, vec![json!({"op":"hide","layer":257})]);
        Ok(())
    }
}
