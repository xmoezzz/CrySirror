// SPDX-License-Identifier: MPL-2.0
//! Unity 2023.2 / 6000.0–6000.7 `AudioRandomContainer`, `AudioContainerElement`,
//! and `AudioSource.resource` / `generatorObject` bindings.
//!
//! Resolves enabled elements from a serialized or script-built
//! `AudioRandomContainer`, selects the next `AudioClip` according to
//! `playbackMode` (Sequential / Shuffle) and `avoidRepeatingLast`, applies
//! optional volume/pitch randomization, and routes playback through the
//! existing `AudioSource` clip transport.
use super::CLASS_AUDIO_CLIP;
use crate::managed::{Fields, Value as Field};
use crate::native::{
    Engine, R, Shared,
    bind::{
        material, on,
        props::{self, P, table},
    },
    math::boolean,
};
use crysirror_dotnet::clr::{Runtime, Value};
use std::collections::{HashMap, VecDeque};

const AS: &str = "UnityEngine.AudioSource";
const ARC: &str = "UnityEngine.Audio.AudioRandomContainer";
const ELEM: &str = "UnityEngine.Audio.AudioContainerElement";
/// Unity 6000.x class IDs for AudioRandomContainer / AudioContainerElement.
const CLASS_ARC: i32 = 1233149941;
const CLASS_ELEM: i32 = 1995898324;

#[derive(Default)]
struct SourceContainer {
    container_id: i32,
    next_index: usize,
    recent: VecDeque<usize>,
}

#[derive(Default)]
pub(crate) struct Containers {
    by_source: HashMap<i32, SourceContainer>,
    /// Script-assigned element lists per AudioRandomContainer asset id.
    elements: HashMap<i32, Vec<i32>>,
}

fn containers(e: &Engine) -> R<std::sync::MutexGuard<'_, Containers>> {
    crate::native::lock(&e.audio_containers, "audio containers")
}

/// Resolves enabled `(clip_id, element_volume)` entries from `container_id`.
fn resolve_elements(e: &Engine, vm: &mut Runtime, container_id: i32) -> R<Vec<(i32, f32)>> {
    let elem_ids: Vec<i32> = {
        let guard = containers(e)?;
        if let Some(list) = guard.elements.get(&container_id) {
            list.clone()
        } else {
            drop(guard);
            let (file, ptrs) = props::with_fields(e, container_id, |f, file| {
                let mut ptrs = Vec::new();
                if let Some(arr) = f.array("m_Elements") {
                    for entry in arr {
                        let ptr = match entry {
                            Field::PPtr(p) => Some(*p),
                            Field::Struct(s) => s.pptr("data").or_else(|| s.pptr("m_AudioClip")),
                            _ => None,
                        };
                        if let Some(p) = ptr {
                            ptrs.push(p);
                        }
                    }
                }
                (file, ptrs)
            })?;
            let mut out = Vec::new();
            for p in ptrs {
                if let Ok(v) = props::resolve_pointer(e, vm, file, Some(p))
                    && let Ok(w) = e.world()
                    && let Ok(id) = w.id(&v)
                {
                    out.push(id);
                }
            }
            out
        }
    };

    let mut clips = Vec::new();
    for elem_id in elem_ids {
        let class = e.world()?.obj(elem_id).map(|o| o.class).unwrap_or(0);
        if class == CLASS_AUDIO_CLIP {
            clips.push((elem_id, 1.0));
            continue;
        }
        let (enabled, vol, pptr, file) = props::with_fields(e, elem_id, |f, file| {
            let enabled = f.bool("m_Enabled").unwrap_or(true);
            let vol = f.float("m_Volume").unwrap_or(1.0) as f32;
            (enabled, vol, f.pptr("m_AudioClip"), file)
        })?;
        if !enabled {
            continue;
        }
        let clip_val = props::resolve_pointer(e, vm, file, pptr).unwrap_or(Value::Null);
        if let Some(clip_id) = e.world()?.try_id(&clip_val) {
            clips.push((clip_id, vol));
        }
    }
    Ok(clips)
}

/// Picks the next clip for `source_id` from `container_id` and assigns it to
/// the `AudioSource` via `set_clip`.
fn select_next_clip(
    e: &Engine,
    vm: &mut Runtime,
    source_val: &Value,
    source_id: i32,
    container_id: i32,
    set_clip: &crysirror_dotnet::clr::runtime::HostCallback,
) -> R<bool> {
    let entries = resolve_elements(e, vm, container_id)?;
    if entries.is_empty() {
        set_clip(vm, &[source_val.clone(), Value::Null])?;
        return Ok(false);
    }
    let (playback_mode, avoid_last, base_vol, vol_rand_on, vol_range, base_pitch, pitch_rand_on, pitch_range) =
        props::with_fields(e, container_id, |f, _| {
            let mode = f.int("m_PlaybackMode").unwrap_or(0) as i32;
            let avoid = f.int("m_AvoidRepeatingLast").unwrap_or(0).max(0) as usize;
            let base_vol = f.float("m_Volume").unwrap_or(1.0) as f32;
            let vol_on = f.bool("m_VolumeRandomizationEnabled").unwrap_or(false);
            let vol_r = f
                .components("m_VolumeRandomizationRange")
                .filter(|v| v.len() >= 2)
                .map(|v| (v[0], v[1]))
                .unwrap_or((0.0, 0.0));
            let base_pitch = f.float("m_Pitch").unwrap_or(1.0) as f32;
            let pitch_on = f.bool("m_PitchRandomizationEnabled").unwrap_or(false);
            let pitch_r = f
                .components("m_PitchRandomizationRange")
                .filter(|v| v.len() >= 2)
                .map(|v| (v[0], v[1]))
                .unwrap_or((0.0, 0.0));
            (mode, avoid, base_vol, vol_on, vol_r, base_pitch, pitch_on, pitch_r)
        })?;

    let chosen_idx = {
        let mut guard = containers(e)?;
        let st = guard
            .by_source
            .entry(source_id)
            .or_insert_with(|| SourceContainer {
                container_id,
                ..Default::default()
            });
        st.container_id = container_id;
        let idx = if playback_mode == 1 {
            // Shuffle: choose among indices not in `recent` (when possible).
            let mut pool: Vec<usize> = (0..entries.len())
                .filter(|i| !st.recent.contains(i))
                .collect();
            if pool.is_empty() {
                pool = (0..entries.len()).collect();
            }
            let r = crate::native::bind::runtime::unit(&mut e.settings()?.random);
            let pick = ((r * pool.len() as f32) as usize).min(pool.len() - 1);
            pool[pick]
        } else {
            // Sequential
            let i = st.next_index % entries.len();
            st.next_index = (i + 1) % entries.len();
            i
        };
        if avoid_last > 0 {
            let cap = avoid_last.min(entries.len().saturating_sub(1));
            if cap > 0 {
                while st.recent.len() >= cap {
                    st.recent.pop_front();
                }
                st.recent.push_back(idx);
            }
        }
        idx
    };

    let (clip_id, elem_vol) = entries[chosen_idx];
    // Apply container volume/pitch with optional randomization.
    let mut vol = base_vol * elem_vol;
    if vol_rand_on {
        let t = crate::native::bind::runtime::unit(&mut e.settings()?.random);
        let db = vol_range.0 + (vol_range.1 - vol_range.0) * t;
        vol = (vol * 10.0f32.powf(db / 20.0)).clamp(0.0, 1.0);
    }
    let mut pitch = base_pitch;
    if pitch_rand_on {
        let t = crate::native::bind::runtime::unit(&mut e.settings()?.random);
        let cents = pitch_range.0 + (pitch_range.1 - pitch_range.0) * t;
        pitch *= 2.0f32.powf(cents / 1200.0);
    }
    props::update_fields(e, source_id, |f| {
        props::set_field(f, "m_Volume", Field::Float(f64::from(vol)));
        props::set_field(f, "m_Pitch", Field::Float(f64::from(pitch)));
    })?;
    let clip_val = e.world()?.wrapper_opt(Some(clip_id));
    set_clip(vm, &[source_val.clone(), clip_val])?;
    Ok(true)
}

pub(crate) fn install(vm: &mut Runtime, e: &Shared) {
    if !e.since(2023, 2) {
        return;
    }
    // Asset constructors and serialized properties for AudioRandomContainer & AudioContainerElement.
    on(vm, e, ARC, &["Internal_Create"], 1, true, |e, vm, a| {
        material::new_asset(e, vm, a[0].as_object()?, CLASS_ARC, "", Fields::default())?;
        Ok(None)
    });
    on(vm, e, ELEM, &["Internal_Create"], 1, true, |e, vm, a| {
        material::new_asset(e, vm, a[0].as_object()?, CLASS_ELEM, "", Fields::default())?;
        Ok(None)
    });
    table(
        vm,
        e,
        ARC,
        &[
            ("volume", "m_Volume", P::Float(1.0)),
            ("pitch", "m_Pitch", P::Float(1.0)),
            ("volumeRandomizationEnabled", "m_VolumeRandomizationEnabled", P::Bool(false)),
            ("pitchRandomizationEnabled", "m_PitchRandomizationEnabled", P::Bool(false)),
            ("volumeRandomizationRange", "m_VolumeRandomizationRange", P::Vec2([0.0, 0.0])),
            ("pitchRandomizationRange", "m_PitchRandomizationRange", P::Vec2([0.0, 0.0])),
            ("playbackMode", "m_PlaybackMode", P::Int(0)),
            ("triggerMode", "m_TriggerMode", P::Int(0)),
            ("automaticTriggerMode", "m_AutomaticTriggerMode", P::Int(0)),
            ("automaticTriggerTime", "m_AutomaticTriggerTime", P::Float(1.0)),
            (
                "automaticTriggerTimeRandomizationEnabled",
                "m_AutomaticTriggerTimeRandomizationEnabled",
                P::Bool(false),
            ),
            (
                "automaticTriggerTimeRandomizationRange",
                "m_AutomaticTriggerTimeRandomizationRange",
                P::Vec2([0.0, 0.0]),
            ),
            ("loopMode", "m_LoopMode", P::Int(0)),
            ("loopCount", "m_LoopCount", P::Int(1)),
            ("loopCountRandomizationEnabled", "m_LoopCountRandomizationEnabled", P::Bool(false)),
            ("loopCountRandomizationRange", "m_LoopCountRandomizationRange", P::Vec2([0.0, 0.0])),
            ("avoidRepeatingLast", "m_AvoidRepeatingLast", P::Int(1)),
        ],
    );
    table(
        vm,
        e,
        ELEM,
        &[
            ("audioClip", "m_AudioClip", P::Object),
            ("volume", "m_Volume", P::Float(1.0)),
            ("enabled", "m_Enabled", P::Bool(true)),
        ],
    );
    on(vm, e, ARC, &["get_elements"], 0, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let ids: Vec<i32> = containers(e)?
            .elements
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let ty = e
            .managed_type_if_loaded(vm, ELEM)?
            .unwrap_or_else(|| vm.builtin("System.Object"));
        let values: Vec<Value> = {
            let w = e.world()?;
            ids.into_iter().map(|i| w.wrapper_opt(Some(i))).collect()
        };
        Ok(Some(Value::Object(vm.new_array(ty, values)?)))
    });
    on(vm, e, ARC, &["set_elements"], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let mut ids = Vec::new();
        if !a[1].is_null() {
            for item in crate::native::bind::renamed6000::elements(vm, &a[1])? {
                if let Some(eid) = e.world()?.try_id(&item) {
                    ids.push(eid);
                }
            }
        }
        containers(e)?.elements.insert(id, ids);
        Ok(None)
    });

    // AudioSource.resource / AudioSource.generatorObject with AudioRandomContainer support.
    if let (Some(get), Some(set)) = (
        crate::native::bind::generated_wrappers::shared(vm, e, AS, "get_clip", 0, false),
        crate::native::bind::generated_wrappers::shared(vm, e, AS, "set_clip", 1, false),
    ) {
        on(vm, e, AS, &["get_resource", "get_generatorObject"], 0, false, move |e, vm, a| {
            let source_id = e.world()?.id(&a[0])?;
            if let Some(cid) = containers(e)?.by_source.get(&source_id).map(|s| s.container_id) {
                return Ok(Some(e.world()?.wrapper_opt(Some(cid))));
            }
            get(vm, a)
        });
        let set_for_res = set.clone();
        on(vm, e, AS, &["set_resource", "set_generatorObject"], 1, false, move |e, vm, a| {
            let source_id = e.world()?.id(&a[0])?;
            let target = {
                let w = e.world()?;
                w.try_id(&a[1])
                    .map(|id| w.obj(id).map(|o| (id, o.class)))
                    .transpose()?
            };
            match target {
                None => {
                    containers(e)?.by_source.remove(&source_id);
                    set_for_res(vm, a)
                }
                Some((_, CLASS_AUDIO_CLIP)) => {
                    containers(e)?.by_source.remove(&source_id);
                    set_for_res(vm, a)
                }
                Some((cid, _)) => {
                    containers(e)?.by_source.insert(
                        source_id,
                        SourceContainer {
                            container_id: cid,
                            ..Default::default()
                        },
                    );
                    select_next_clip(e, vm, &a[0], source_id, cid, &set_for_res)?;
                    Ok(None)
                }
            }
        });
        on(vm, e, AS, &["SkipToNextElementIfHasContainer"], 0, false, move |e, vm, a| {
            let source_id = e.world()?.id(&a[0])?;
            let cid = containers(e)?.by_source.get(&source_id).map(|s| s.container_id);
            if let Some(cid) = cid {
                select_next_clip(e, vm, &a[0], source_id, cid, &set)?;
            }
            Ok(None)
        });
    }
    on(vm, e, AS, &["get_isContainerPlaying"], 0, false, |e, _, a| {
        let source_id = e.world()?.id(&a[0])?;
        let has_container = containers(e)?.by_source.contains_key(&source_id);
        let playing = has_container
            && e.audio()?
                .voices
                .get(&source_id)
                .is_some_and(|v| v.playing);
        Ok(boolean(playing))
    });
    on(vm, e, AS, &["GetAudioRandomContainerRuntimeMeterValue"], 0, false, |e, _, a| {
        let source_id = e.world()?.id(&a[0])?;
        let playing = containers(e)?.by_source.contains_key(&source_id)
            && e.audio()?
                .voices
                .get(&source_id)
                .is_some_and(|v| v.playing);
        Ok(Some(Value::F32(if playing { 0.5 } else { 0.0 })))
    });
}
