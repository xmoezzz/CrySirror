// SPDX-License-Identifier: MPL-2.0
//! Tile maps retain a guest variable ID. Recheck its shape before each use
//! because an AX program may resize or retype the original array.
use super::*;
use memory::Slot;

#[derive(Serialize, Deserialize)]
pub(super) struct Map {
    var: usize,
    dims: [i32; 2],
    visible: [i32; 2],
    pub(super) scroll: [i32; 2],
    src: i32,
    cell: [i32; 2],
    blend: i32,
    block_mask: i32,
    active_mask: i32,
    notice: i32,
    gravity: i32,
    wipe: i32,
    group: i32,
    animation: i32,
    flags: i32,
    attrs: Vec<u16>,
    hits: Vec<[i32; 7]>,
}

impl Map {
    pub(super) fn valid(&self) -> bool {
        self.dims.into_iter().all(|n| (1..=262144).contains(&n))
            && i64::from(self.dims[0]) * i64::from(self.dims[1]) <= 262144
            && self
                .visible
                .into_iter()
                .chain(self.cell)
                .all(|n| (1..=8192).contains(&n))
            && self.scroll.iter().all(|&n| (0..=1 << 28).contains(&n))
            && matches!(self.attrs.len(), 0 | 4096)
            && self.hits.len() <= 16384
    }
    fn attr(&self, n: i32) -> i32 {
        if !(0..4096).contains(&n) {
            return -1;
        }
        i32::from(*self.attrs.get(n as usize).unwrap_or(&0))
    }
    fn index(&self, x: i32, y: i32) -> usize {
        ((y % self.dims[1]) * self.dims[0] + x % self.dims[0]) as usize
    }
    fn scan(&mut self, cells: &mut [V], fetch: bool, args: &[V], gfx: &mut Screen) -> Result<i32> {
        let a = |i, d| arg(args, i, d);
        if !fetch {
            self.scroll = [a(3, 0).max(0), a(4, 0).max(0)];
        }
        ensure!(self.valid(), "invalid tile map");
        let [cw, ch] = gfx.cell_size(self.src)?;
        let [x, y] = self.scroll;
        let (dx, dy) = (x % cw, y % ch);
        let (mut start_x, mut start_y) = (x / cw, y / ch);
        let (mut cols, mut rows) = (
            self.visible[0] + i32::from(dx != 0),
            self.visible[1] + i32::from(dy != 0),
        );
        if fetch {
            let count = a(2, 1);
            ensure!((0..=8192).contains(&count), "bad map fetch size");
            let dir = a(1, 1);
            match dir {
                0 => {
                    start_y += rows;
                    rows = count;
                }
                1 => {
                    start_x += cols;
                    cols = count;
                }
                2 => {
                    rows = count.min(start_y);
                    start_y -= rows;
                }
                3 => {
                    cols = count.min(start_x);
                    start_x -= cols;
                }
                4 => {}
                _ => return Ok(-2),
            }
            if matches!(dir, 0 | 2) && start_x > 0 {
                cols += 2;
            }
            if matches!(dir, 1 | 3) && start_y > 0 {
                rows += 2;
            }
            if self.attrs.is_empty() {
                return Ok(-3);
            }
            self.hits.clear();
        }
        ensure!(cols * rows <= 8192, "map draw budget");
        let mut items = Vec::new();
        let mut events = 0;
        for j in 0..rows {
            for i in 0..cols {
                let (tx, ty) = (start_x + i, start_y + j);
                let n = self.index(tx, ty);
                let raw = cells[n].int();
                let tile = raw & 65535;
                if tile == 0 && (fetch || self.blend >> 8 != 0) {
                    continue;
                }
                let attr = self.attr(tile);
                ensure!(attr >= 0, "invalid tile id");
                if !self.attrs.is_empty()
                    && self.group >= 0
                    && (if self.group & 16 == 0 {
                        self.group != attr & 15
                    } else {
                        self.group & attr & 15 == 0
                    })
                {
                    continue;
                }
                let event = attr & 192 == 64;
                if fetch {
                    let mut hit = |kind| {
                        self.hits.push([
                            kind,
                            tile,
                            attr,
                            tx,
                            ty,
                            tx.wrapping_mul(cw),
                            ty.wrapping_mul(ch),
                        ])
                    };
                    if attr & 16 != 0 && raw >= 0 {
                        hit(5);
                        if self.flags & 1 != 0 {
                            cells[n] = V::I(raw | i32::MIN);
                        }
                    }
                    if event && self.flags & 2 != 0 {
                        hit(4);
                        if self.flags & 4 != 0 {
                            cells[n] = V::I(0);
                        }
                    }
                } else {
                    events += i32::from(event);
                    let tile = if attr & 32 != 0 {
                        tile.wrapping_add(self.animation)
                    } else {
                        tile
                    };
                    items.push([
                        a(1, 0).wrapping_add(i * cw - dx),
                        a(2, 0).wrapping_add(j * ch - dy),
                        tile,
                    ]);
                }
            }
        }
        if fetch {
            return Ok(self.hits.len() as i32);
        }
        gfx.map_cells(self.src, self.blend, items)?;
        Ok(events)
    }
    fn sweep(
        &mut self,
        cells: &[V],
        args: &[V],
        slots: &[Sprite],
        patterns: &BTreeMap<i32, Pattern>,
    ) -> Result<i32> {
        let a = |i, d| arg(args, i, d);
        let shift = if a(7, 0) == 0 { 0 } else { 16 };
        let mut pos = [a(1, 0), a(2, 0)];
        let extent = [a(3, 16), a(4, 16)];
        ensure!(
            extent.iter().all(|n| (1..=8192).contains(n)),
            "invalid hit rectangle"
        );
        self.hits.clear();
        let mut previous = None;
        for axis in 0..2 {
            let cross = 1 - axis;
            let goal = pos[axis]
                .checked_add(a(5 + axis, 0))
                .context("map coordinate overflow")?;
            let steps = (goal >> shift).abs_diff(pos[axis] >> shift);
            ensure!(
                u64::from(steps) * extent[cross] as u64 <= 262144,
                "map sweep budget"
            );
            if axis == 1 && extent[0] > 1 && goal > pos[axis] {
                ensure!(
                    u64::from(steps) * slots.len() as u64 <= 16_777_216,
                    "sprite platform sweep budget"
                );
            }
            let dir = if goal > pos[axis] { 1 } else { -1 };
            let mut blocked = false;
            for _ in 0..steps {
                let mut edge = pos.map(|n| n >> shift);
                edge[axis] = edge[axis].saturating_add(if dir > 0 { extent[axis] } else { -1 });
                let before = self.hits.len();
                let mut last = [0; 4];
                for i in 0..extent[cross] {
                    let mut point = edge;
                    point[cross] = point[cross].saturating_add(i);
                    if point.iter().any(|&n| n < 0) {
                        continue;
                    }
                    let (x, y) = (point[0] / self.cell[0], point[1] / self.cell[1]);
                    if x >= self.dims[0] || y >= self.dims[1] {
                        continue;
                    }
                    let tile = cells[self.index(x, y)].int() & 65535;
                    let attr = self.attr(tile);
                    ensure!(attr >= 0, "invalid hit tile");
                    let floor =
                        axis == 1 && dir > 0 && extent[0] > 1 && point[1] % self.cell[1] == 0;
                    last = [tile, attr, x, y];
                    if attr & self.active_mask != 0
                        || attr & 255 >= 192
                        || floor && attr & 255 >= 128
                    {
                        self.hits.truncate(before);
                        self.hits
                            .push([axis as i32 + 1, tile, attr, x, y, pos[0], pos[1]]);
                        blocked = true;
                        break;
                    }
                    if attr & 192 == 64 && previous != Some((x, y)) {
                        ensure!(self.hits.len() < 16380, "map hit budget");
                        self.hits.push([4, tile, attr, x, y, point[0], point[1]]);
                        previous = Some((x, y));
                    }
                }
                if !blocked && axis == 1 && dir > 0 && extent[0] > 1 {
                    let [x, y] = edge;
                    if let Some((id, Sprite(t, _))) =
                        slots.iter().enumerate().find(|(_, Sprite(t, _))| {
                            if t[0] == 0 || t[0] & 0x10000 != 0 || t[26] & 0x10000 == 0 {
                                return false;
                            }
                            let Some(p) = patterns.get(&t[7]) else {
                                return false;
                            };
                            let (a, b) = (t[1] >> 16, t[2] >> 16);
                            x < a + p.rect[2]
                                && x.saturating_add(extent[0]) >= a
                                && y < b + p.rect[3]
                                && y.saturating_add(1) >= b
                        })
                    {
                        self.hits.truncate(before);
                        self.hits
                            .push([6, id as i32, 0, t[1] >> 16, t[2] >> 16, x, y]);
                        self.hits
                            .push([2, last[0], last[1], last[2], last[3], pos[0], pos[1]]);
                        blocked = true;
                    }
                }
                if blocked {
                    break;
                }
                pos[axis] = pos[axis].saturating_add(dir << shift);
            }
            if !blocked {
                pos[axis] = goal;
            }
        }
        self.hits.push([0, 0, 0, 0, 0, pos[0], pos[1]]);
        Ok(self.hits.len() as i32)
    }
}

impl Machine {
    pub(super) fn map_bind(&mut self, p: &Program, h: &mut Host, t: &mut &[Token]) -> Result<()> {
        let mut parts = modules::args(t, false)?.into_iter();
        let mut first = parts.next().context("missing map ID")?;
        let id = arg(&self.args(p, Some(h), &mut first, false, 0)?, 0, 0).max(0);
        let mut field = parts.next().context("missing map array")?;
        let (var, _) = self.operand(p, h, &mut field)?;
        ensure!(field.is_empty(), "expected integer array");
        let mut values = [16, 16, 16, 16, 0, 0];
        for (dst, mut part) in values.iter_mut().zip(parts) {
            *dst = arg(&self.tail_args(p, h, &mut part)?, 0, *dst);
        }
        let [w, height, cols, rows, src, flags] = values;
        self.stat = -1;
        if id >= self.sprites.map_limit || values[..4].iter().any(|&n| n < 1) {
            return Ok(());
        }
        let a = &self.vars[var];
        ensure!(
            matches!(a.cells.first(), Some(V::I(_))) && w as usize * height as usize <= a.dim[0],
            "map needs a contiguous integer array"
        );
        let map = Map {
            var,
            dims: [w, height],
            visible: [cols, rows],
            src,
            cell: self.gfx.cell_size(src)?,
            scroll: [0; 2],
            flags,
            blend: if flags & 1 == 0 { 1023 } else { 0 },
            block_mask: 0,
            active_mask: 0,
            notice: 0,
            gravity: 0,
            wipe: -1,
            group: -1,
            animation: 0,
            attrs: vec![],
            hits: vec![],
        };
        ensure!(map.valid(), "invalid map dimensions");
        self.sprites.maps.insert(id, map);
        self.stat = id;
        Ok(())
    }
    pub(super) fn map_op(
        &mut self,
        k: i32,
        args: &[V],
        out: Option<Slot>,
        utf8: bool,
    ) -> Result<()> {
        let a = |i, d| arg(args, i, d);
        let (id, x, y) = (a(0, 0), a(1, 0), a(2, 0));
        self.stat = -1;
        let Some(m) = self.sprites.maps.get_mut(&id) else {
            return Ok(());
        };
        let v = self.vars.get_mut(m.var).context("missing map array")?;
        let n = (m.dims[0] * m.dims[1]) as usize;
        ensure!(
            matches!(v.cells.first(), Some(V::I(_))) && v.dim[0] >= n,
            "map array changed"
        );
        let cells = v.cells.get_mut(..n).context("map array shortened")?;
        self.stat = match k {
            0x229 | 0x238 => m.scan(cells, k == 0x238, args, &mut self.gfx)?,
            0x22a => {
                let bytes = value::encoded(&string(args, 3)?, utf8);
                ensure!(x >= 0 && bytes.len() < 256, "invalid map message");
                let (mut col, mut row) = (x, y);
                let mut it = bytes.into_iter().peekable();
                while let Some(b) = it.next() {
                    if b == 0 || row < 0 || row >= m.dims[1] {
                        break;
                    }
                    if b == 13 {
                        it.next_if_eq(&10);
                        row += 1;
                        col = x;
                    }
                    if col < m.dims[0] && row < m.dims[1] {
                        cells[m.index(col, row)] = V::I((b as i8 as i32).wrapping_add(a(4, 0)));
                    }
                    col = col.saturating_add(1);
                }
                0
            }
            0x22e => {
                match y {
                    0 => m.blend = x,
                    1 => m.animation = x,
                    2 => m.group = x,
                    3 => m.notice = x,
                    4 => m.wipe = x,
                    5 => m.block_mask = x,
                    6 => {
                        m.gravity = x;
                        return Ok(());
                    }
                    16 => m.flags = x,
                    _ => bail!("unsupported map parameter {y}"),
                }
                0
            }
            0x22f => {
                let end = a(2, 65535);
                m.attrs.resize(4096, 0);
                if !(0..4096).contains(&x) {
                    return Ok(());
                }
                if x <= end {
                    m.attrs[x as usize..=end.min(4095) as usize].fill(a(3, 0) as u16);
                }
                if end >= 4095 { -1 } else { 0 }
            }
            0x230 => m.sweep(cells, args, &self.sprites.slots, &self.sprites.patterns)?,
            0x231 | 0x232 => {
                let (var, at) = out.context("missing map output")?;
                if k == 0x232 {
                    let attr = m.attr(x);
                    self.set(var, at, vec![V::I(attr)])?;
                    attr
                } else {
                    let (at, values) = if x < 0 {
                        (at, vec![V::I(m.hits.len() as i32)])
                    } else if let Some(hit) = m.hits.get(x as usize) {
                        (0, hit.iter().copied().map(V::I).collect())
                    } else {
                        return Ok(());
                    };
                    self.set(var, at, values)?;
                    0
                }
            }
            0x233 => {
                self.sprites.map_flags = x;
                self.sprites.link = Some(id);
                0
            }
            _ => unreachable!(),
        };
        Ok(())
    }
}

impl Sprites {
    // Resolve a fixed-point move against the linked map, preserving the hit
    // stream for es_getbghit. False means the ordinary velocity path applies.
    pub(super) fn vector(
        &mut self,
        slot: usize,
        v: &mut [i32; 32],
        vars: &mut [Array],
        seed: &mut u32,
    ) -> Result<bool> {
        ensure!(
            v[26] & !0x31d00 == 0,
            "unsupported sprite/map collision flags"
        );
        let mut delta = [0; 2];
        v[30] = 0;
        for i in 0..2 {
            v[3 + i] = v[3 + i].wrapping_add(v[9 + i] << 8);
            delta[i] = v[3 + i];
            if delta[i] >> 16 == 0 && v[9 + i] != 0 {
                delta[i] = v[9 + i].signum() << 16;
            }
            if let Some(sp) = self.slots.get(v[27] as usize) {
                delta[i] = delta[i]
                    .wrapping_add(sp.0[i + 1])
                    .wrapping_sub(v[28 + i])
                    .wrapping_sub(v[1 + i]);
                v[30] |= 1024;
            }
        }
        if v[20] & 65536 == 0 {
            return Ok(false);
        }
        let pat = self.pattern(v[7])?;
        let Some(map) = self.maps.get_mut(&(v[20] & 65535)) else {
            return Ok(false);
        };
        let n = (map.dims[0] * map.dims[1]) as usize;
        let cells = vars
            .get_mut(map.var)
            .and_then(|a| a.cells.get_mut(..n))
            .context("map variable changed")?;
        ensure!(matches!(cells.first(), Some(V::I(_))), "non-integer map");
        let [ox, oy, w, h] = pat.hit.unwrap_or_else(|| {
            let [_, _, w, h] = pat.rect;
            let (sx, sy) = (w * pat.rate / 100, h * pat.rate / 100);
            [(w - sx) / 2, (h - sy) / 2, sx, sy]
        });
        let (x, y) = (v[1].wrapping_add(ox << 16), v[2].wrapping_add(oy << 16));
        if x >= 0 && y >= 0 {
            let (tx, ty) = ((x >> 16) / map.cell[0], (y >> 16) / map.cell[1]);
            if tx < map.dims[0] && ty < map.dims[1] {
                v[30] |= map.attr(cells[map.index(tx, ty)].int() & 65535) & 255;
            }
        }
        if delta == [0; 2] {
            return Ok(false);
        }
        map.active_mask = if v[26] & 1024 != 0 { map.block_mask } else { 0 };
        map.sweep(
            cells,
            &[0, x, y, w, h, delta[0], delta[1], 1].map(V::I),
            &self.slots,
            &self.patterns,
        )?;
        let mut platform = None;
        for &[kind, tile, _, mx, my, hx, hy] in &map.hits {
            match kind {
                0 => {
                    v[1] = hx.wrapping_sub(ox << 16);
                    v[2] = hy.wrapping_sub(oy << 16);
                }
                1 | 2 => {
                    let i = kind as usize - 1;
                    v[30] |= 256 << i;
                    if v[i + 9] != 0 && v[i + 9].signum() == delta[i].signum() {
                        v[30] |= 1024;
                    }
                    v[3 + i] = if v[0] & (8192 << i) == 0 {
                        0
                    } else if i == 1 && v[12] & 2 != 0 {
                        -(v[4].saturating_abs().wrapping_mul(v[11]) >> 8) * v[4].signum()
                    } else {
                        v[3 + i].wrapping_neg()
                    };
                }
                6 if v[26] & 0x20000 != 0 => platform = Some(tile),
                4 if v[26] & 0x1000 != 0 => cells[map.index(mx, my)] = V::I(0),
                _ => {}
            }
        }
        if v[30] & 768 != 0 && v[26] & 2048 != 0 {
            v[0] = 0;
            let deco = map.wipe;
            if deco >= 0 {
                // Deletion precedes allocation. A full pool can reuse this exact slot.
                self.slots[slot].0 = *v;
                self.decorate([v[1] >> 16, v[2] >> 16], deco, seed)?;
                *v = self.slots[slot].0;
            }
            return Ok(true);
        }
        v[27] = -1;
        if let Some(id) = platform
            && let Some(Sprite(t, _)) = self.slots.get(id as usize)
        {
            v[2] = t[2].wrapping_sub(pat.rect[3] << 16);
            v[30] |= 1024;
            v[27] = id;
            v[28] = t[1].wrapping_sub(v[1]);
            v[29] = t[2].wrapping_sub(v[2]);
        }
        Ok(true)
    }
}
