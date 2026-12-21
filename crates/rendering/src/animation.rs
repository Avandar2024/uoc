//! Renderer-only cues. A cue never mutates GameState or changes authoritative positions.
//! Playback and easing are intentionally unimplemented until legacy timing is verified.
use bevy::prelude::*;
use std::collections::VecDeque;
use uoc_domain::HexId;
use uoc_presentation::{PresentationCue, VisibleKey};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VisualCue {
    Enter {
        key: VisibleKey,
        at: HexId,
    },
    Move {
        key: VisibleKey,
        from: HexId,
        to: HexId,
    },
    Exit {
        key: VisibleKey,
    },
}

#[derive(Resource, Default)]
pub struct VisualCueQueue {
    pending: VecDeque<VisualCue>,
    discarded: u64,
}
impl VisualCueQueue {
    /// Bound memory even if an animation consumer is not yet installed.
    const CAPACITY: usize = 4096;
    pub fn drain(&mut self) -> impl Iterator<Item = VisualCue> + '_ {
        self.pending.drain(..)
    }
    pub fn len(&self) -> usize {
        self.pending.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
    pub fn discarded(&self) -> u64 {
        self.discarded
    }
    fn push(&mut self, cue: VisualCue) {
        if self.pending.len() == Self::CAPACITY {
            self.pending.pop_front();
            self.discarded = self.discarded.saturating_add(1);
        }
        self.pending.push_back(cue);
    }
}

pub(crate) fn reset_cues(
    _: On<uoc_presentation::ProjectionReset>,
    mut queue: ResMut<VisualCueQueue>,
) {
    queue.pending.clear();
}

pub(crate) fn collect_projection_cues(
    mut messages: MessageReader<PresentationCue>,
    mut queue: ResMut<VisualCueQueue>,
) {
    for cue in messages.read() {
        queue.push(match cue {
            PresentationCue::Appeared { id, at } => VisualCue::Enter { key: *id, at: *at },
            PresentationCue::Relocated { id, from, to } => VisualCue::Move {
                key: *id,
                from: *from,
                to: *to,
            },
            PresentationCue::Disappeared { id } => VisualCue::Exit { key: *id },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uoc_domain::UnitId;
    #[test]
    fn deferred_reset_clears_previous_queue_before_new_cues() {
        use uoc_presentation::{BridgeStage, PresentationPlugin, ProjectionReset};
        let mut app = App::new();
        app.add_plugins(PresentationPlugin)
            .init_resource::<VisualCueQueue>()
            .add_observer(reset_cues)
            .add_systems(
                Update,
                (|mut commands: Commands, mut cues: MessageWriter<PresentationCue>| {
                    commands.trigger(ProjectionReset);
                    cues.write(PresentationCue::Appeared {
                        id: VisibleKey::OwnUnit(UnitId(2)),
                        at: HexId(5),
                    });
                })
                .in_set(BridgeStage::PublishObservation),
            )
            .add_systems(Update, collect_projection_cues.in_set(BridgeStage::Animate));
        app.world_mut()
            .resource_mut::<VisualCueQueue>()
            .push(VisualCue::Exit {
                key: VisibleKey::OwnUnit(UnitId(1)),
            });
        app.update();
        assert_eq!(
            app.world_mut()
                .resource_mut::<VisualCueQueue>()
                .drain()
                .collect::<Vec<_>>(),
            vec![VisualCue::Enter {
                key: VisibleKey::OwnUnit(UnitId(2)),
                at: HexId(5)
            }]
        );
    }
    #[test]
    fn queue_is_bounded_even_without_playback() {
        let mut queue = VisualCueQueue::default();
        for _ in 0..(VisualCueQueue::CAPACITY + 10) {
            queue.push(VisualCue::Exit {
                key: VisibleKey::OwnUnit(UnitId(7)),
            });
        }
        assert_eq!(queue.len(), VisualCueQueue::CAPACITY);
        assert_eq!(queue.discarded(), 10);
    }
}
