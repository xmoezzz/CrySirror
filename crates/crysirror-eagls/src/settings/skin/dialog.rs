// SPDX-License-Identifier: MPL-2.0
//! CHANGE 454c20 sends WM_APP+7 to open a Windows settings dialog.
//! Present the VM's controls inside the host canvas on all targets.
use super::*;
pub(in crate::settings) struct Dialog {
    area: Rect,
    rows: Vec<Rect>,
    close: Rect,
    config: bool,
}
impl Dialog {
    pub(in crate::settings) fn new(form: Form, [w, h]: [i32; 2]) -> Option<Self> {
        if !matches!(form, Form::Config | Form::Quit | Form::Title) || w < 500 || h < 316 {
            return None;
        }
        let config = form == Form::Config;
        let height = if config { 296 } else { 156 };
        let x = (w - 480) / 2;
        let y = (h - height) / 2;
        let rows = if config {
            (0..4).map(|i| [x + 20, y + 48 + i * 44, 440, 40]).collect()
        } else {
            vec![[x + 354, y + 103, 104, 32], [x + 234, y + 103, 104, 32]]
        };
        Some(Self {
            area: [x, y, 480, height],
            rows,
            close: [x + 354, y + height - 52, 104, 32],
            config,
        })
    }
    pub(in crate::settings) fn hit(&self, pt: [i32; 2]) -> Option<(usize, bool)> {
        if self.config && inside(self.close, pt) {
            return Some((self.rows.len(), false));
        }
        self.rows
            .iter()
            .position(|&r| inside(r, pt))
            .map(|i| (i, self.config && i == 0 && pt[0] < self.area[0] + 380))
    }
}
impl Player {
    pub(in crate::settings) fn draw_dialog(
        &mut self,
        host: &mut dyn HostServices,
        dialog: Dialog,
        form: Form,
        row: usize,
        fields: &[&str],
    ) -> Result<()> {
        let mut b = Batch::default();
        let [x, y, w, h] = dialog.area;
        let ink = [28, 35, 44];
        let white = [255; 3];
        let blue = [28, 104, 177, 255];
        b.block([x - 1, y - 1, w + 2, h + 2], [88, 99, 112, 255]);
        b.block(dialog.area, [244, 245, 247, 255]);
        b.block([x, y, w, 34], [255, 255, 255, 255]);
        b.text(
            [x + 12, y + 6, 430, 26],
            if dialog.config {
                "システム設定"
            } else {
                "確認"
            },
            16,
            ink,
        );
        if dialog.config {
            for (i, (&r, label)) in dialog
                .rows
                .iter()
                .zip([
                    "メッセージスピード",
                    "マウスカーソル自動移動",
                    "エフェクト速度",
                    "既読文字色",
                ])
                .enumerate()
            {
                let [l, t, _, _] = r;
                b.block(
                    r,
                    if row == i {
                        [216, 233, 250, 255]
                    } else {
                        [255, 255, 255, 255]
                    },
                );
                b.text([l + 12, t + 9, 272, 26], label, 17, ink);
                if i == 0 {
                    b.text(
                        [l + 309, t + 9, 130, 26],
                        &format!("－   {:03}   ＋", self.state.regs.int(fields[i])?),
                        17,
                        ink,
                    );
                } else {
                    let enabled = if i == fields.len() {
                        self.progress.enabled()
                    } else {
                        self.state.regs.int(fields[i])? != 0
                    };
                    b.block(
                        [l + 337, t + 6, 84, 28],
                        if enabled { blue } else { [114, 119, 127, 255] },
                    );
                    b.text(
                        [l + 360, t + 10, 58, 24],
                        if enabled { "ON" } else { "OFF" },
                        16,
                        white,
                    );
                }
            }
            b.block(dialog.close, blue);
            b.text(
                [dialog.close[0] + 26, dialog.close[1] + 5, 72, 26],
                "閉じる",
                16,
                white,
            );
        } else {
            let title = if form == Form::Quit {
                "ゲームを終了しますか？"
            } else if self.state.regs.int(":SceneFlg")? != 0 {
                "回想を終了しますか？"
            } else {
                "タイトルに戻りますか？"
            };
            b.text([x + 24, y + 54, 430, 34], title, 18, ink);
            for (i, &r) in dialog.rows.iter().enumerate() {
                b.block(r, if row == i { blue } else { [221, 226, 232, 255] });
                b.text(
                    [r[0] + 26, r[1] + 5, 76, 24],
                    if i == 0 { "いいえ" } else { "はい" },
                    16,
                    if i == row { white } else { ink },
                );
            }
        }
        self.publish_panel(host, b)
    }
}
