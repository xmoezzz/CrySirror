// SPDX-License-Identifier: MPL-2.0
//! The effect vocabulary is declared by ##REG in define2. Animation,
//! camera operations and resampling belong to the shared transition API.
use super::*;

#[derive(Serialize, Deserialize)]
pub(super) struct Phase {
    pub(super) until: u64,
    pub(super) covered: bool,
}

fn projection(id: u32) -> Result<Value> {
    Ok(match id {
        0 => Value::Null,
        1..=4 | 11..=14 | 21..=24 => {
            let direction = id % 10 - 1;
            json!({"kind":"band_reveal","direction":direction,"width":if direction<2 {480}else{640}})
        }
        7..=9 => json!({"kind":"crossfade"}),
        31 => json!({"kind":"camera_hold","amplitude":6,"overscan":32}),
        32 | 33 => {
            json!({"kind":"bounce","count":4,"vector":if id==32{[8,0]}else{[0,8]},"damped":true})
        }
        34..=37 => json!({"kind":"slide","direction":([2,3,0,1][(id-34)as usize])}),
        38 | 39 => {
            json!({"kind":"scene_motion","incoming":true,"direction":[if id==38 {1}else{-1},0]})
        }
        40 => json!({"kind":"centre_reveal","axes":[true,false]}),
        41..=47 => {
            let direction = match id {
                42 => [1, -1],
                43 => [1, 1],
                44 => [-1, -1],
                45 => [-1, 1],
                _ => [0, 0],
            };
            json!({"kind":"scene_motion","incoming":true,"direction":direction,
                "zoom_percent":if id==46 {160}else{20},"fade":true})
        }
        48 | 49 => json!({"kind":"spin_zoom","reverse":id==48}),
        _ => bail!("unrecognized SaiSys effect {id}"),
    })
}

pub(super) fn present(
    scene: &scene::Scene,
    id: ClientId,
    h: &mut dyn HostServices,
    reveal: bool,
    enabled: bool,
) -> Result<(Vec<Value>, Option<Phase>)> {
    let effect = projection(scene.effect)?;
    if !enabled {
        return Ok((scene.visuals(id, h)?, None));
    }
    let covered = !reveal && matches!(scene.effect,7|8|11..=14|21..=24);
    let mut ops = if covered {
        let c = if matches!(scene.effect, 7 | 11..=14) {
            255
        } else {
            0
        };
        vec![
            json!({"op":"put","layer":{"id":10,"rect":[0,0,640,480],"order":[10,0],"paint":{"kind":"solid","color":[c,c,c,255]}}}),
        ]
    } else {
        scene.visuals(id, h)?
    };
    if effect.is_null() {
        return Ok((ops, None));
    }
    // The dictionary gives directions and families, but no interval.
    // Use a short host-time interval per phase.
    let ms = if covered || reveal { 120 } else { 240 };
    let spec = json!({"op":"transition","transition":{"effect":effect,"duration_ms":ms}});
    ops.insert(0, spec);
    Ok((
        ops,
        Some(Phase {
            until: h.now_ms().saturating_add(ms),
            covered,
        }),
    ))
}

#[test]
fn declared_effects_only() {
    for n in 0..=50 {
        assert_eq!(
            projection(n).is_ok(),
            matches!(n,0..=4|7..=9|11..=14|21..=24|31..=49)
        );
    }
}
