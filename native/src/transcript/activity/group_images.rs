use rune::El;

use crate::State;
use crate::images::Source;
use crate::step_summary::images_of;
use crate::turns::Step;
use crate::ui::attachments;
use crate::ui::lightbox::Shot;

/// Pictures the group's calls returned, below its lines: seen without opening a call.
pub fn view(s: &State, key: &str, steps: &[Step]) -> Option<El> {
    let session = s.conversation.session?;
    let shots: Vec<Shot> = images_of(steps)
        .into_iter()
        .map(|image| Shot {
            source: Source::Entry {
                session,
                entry: image.entry,
                index: image.index,
            },
            name: image.name,
        })
        .collect();
    (!shots.is_empty()).then(|| attachments::thumbs(s, &format!("{key}/image"), &shots))
}
