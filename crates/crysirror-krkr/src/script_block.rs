//! `[iscript]` blocks of the native KAG parser as resumable calls.
//!
//! KiriKiri runs a block inside `KAGParser.getNextTag`, and everything in it is
//! synchronous. Here an image, a font or a pixel read can need another host
//! step. So `getNextTag` parks its caller, the block runs as an ordinary event
//! call that can suspend, and the same `getNextTag` instruction then runs again
//! and continues after the block. An exception of the block comes out of that
//! second call, where the script can catch it.
use super::*;
use crate::natives::Rt;
use crysirror_tjs2::{TjsError, runtime::ObjectHandle};

pub(crate) struct ScriptBlock {
    owner: ObjectHandle,
    storage: String,
    script: String,
    line: i64,
    phase: Phase,
}
enum Phase {
    /// The native call has asked for the block and is not parked yet.
    Requested,
    /// The caller is the top one of this many parked calls.
    Running(usize),
    Done(std::result::Result<(), TjsError>),
}
impl ScriptBlock {
    pub(crate) fn roots(&self, out: &mut Vec<ObjectHandle>) {
        out.push(self.owner);
        if let Phase::Done(Err(error)) = &self.phase {
            out.extend(error.exception_object);
        }
    }
}
/// The result of a block that has run since the last `getNextTag` of `owner`.
pub(crate) fn take_result(rt: &mut Rt, owner: ObjectHandle) -> std::result::Result<(), TjsError> {
    let block = &mut rt.host_mut().script_block;
    if !block.as_ref().is_some_and(|b| b.owner == owner && matches!(b.phase, Phase::Done(_))) {
        return Ok(());
    }
    match block.take().map(|b| b.phase) {
        Some(Phase::Done(result)) => result,
        _ => Ok(()),
    }
}
/// False when the block has to run inside the native call: the caller cannot
/// suspend, or another block is active.
pub(crate) fn request(rt: &mut Rt, owner: ObjectHandle, storage: &str, script: &str, line: i64) -> bool {
    let host = rt.host_mut();
    if !host.can_suspend || host.script_block.is_some() {
        return false;
    }
    host.script_block = Some(ScriptBlock {
        owner,
        storage: storage.into(),
        script: script.into(),
        line,
        phase: Phase::Requested,
    });
    true
}
impl KrkrVm {
    /// Starts a requested block and returns to its caller after the end.
    pub(super) fn script_block_boundary(&mut self) -> anyhow::Result<()> {
        let rt = self.rt.as_mut().unwrap();
        let suspended = rt.is_suspended();
        let parked = rt.parked_call_count();
        let Some(block) = &mut rt.host_mut().script_block else {
            return Ok(());
        };
        let result = match block.phase {
            Phase::Requested if suspended => {
                block.phase = Phase::Running(parked + 1);
                let (owner, storage, script, line) =
                    (block.owner, block.storage.clone(), std::mem::take(&mut block.script), block.line);
                rt.park_suspended_call()?;
                rt.host_mut().can_suspend = true;
                crate::kag::run_script_block(rt, owner, &storage, script, line)
            }
            Phase::Running(depth) if !suspended && parked == depth => Ok(()),
            _ => return Ok(()),
        };
        self.finish_script_block(result)
    }
    /// `result` of the block or of one of its steps.
    pub(super) fn finish_script_block(&mut self, result: std::result::Result<(), TjsError>) -> anyhow::Result<()> {
        let rt = self.rt.as_mut().unwrap();
        let parked = rt.parked_call_count();
        let active = matches!(&rt.host().script_block, Some(b) if matches!(b.phase, Phase::Running(depth) if depth == parked));
        if !active {
            return result.map_err(|e| anyhow::anyhow!("{e}"));
        }
        if result.is_ok() && rt.is_suspended() {
            return Ok(());
        }
        rt.host_mut().script_block.as_mut().unwrap().phase = Phase::Done(result);
        rt.retry_parked_call()?;
        Ok(())
    }
}
