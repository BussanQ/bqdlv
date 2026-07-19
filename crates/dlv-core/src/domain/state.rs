use dlv_contracts::TaskState;

pub fn can_transition(from: TaskState, to: TaskState) -> bool {
    use TaskState::*;

    matches!(
        (from, to),
        (Draft, Probing | ResolvingMetadata | Removing)
            | (Probing, Queued | Failed | Pausing | Removing)
            | (
                ResolvingMetadata,
                AwaitingFileSelection | Failed | Pausing | Removing
            )
            | (AwaitingFileSelection, Queued | Removing | Failed)
            | (Queued, Downloading | Paused | Removing | Failed)
            | (
                Downloading,
                Verifying | Pausing | Interrupted | Failed | Removing
            )
            | (Verifying, Completed | Seeding | Failed | Interrupted)
            | (Pausing, Paused | Failed)
            | (Paused, Queued | Downloading | Removing)
            | (Interrupted, Queued | Paused | Removing | Failed)
            | (Completed, Removing | Seeding)
            | (Seeding, Pausing | Paused | Completed | Removing | Failed)
            | (Failed, Queued | Removing)
            | (Removing, Removed)
    ) || from == to
}

#[cfg(test)]
mod tests {
    use dlv_contracts::TaskState;

    use super::can_transition;

    #[test]
    fn rejects_skipping_download_lifecycle() {
        assert!(!can_transition(TaskState::Draft, TaskState::Completed));
        assert!(!can_transition(TaskState::Paused, TaskState::Completed));
    }

    #[test]
    fn permits_expected_pause_and_resume_flow() {
        assert!(can_transition(TaskState::Downloading, TaskState::Pausing));
        assert!(can_transition(TaskState::Pausing, TaskState::Paused));
        assert!(can_transition(TaskState::Paused, TaskState::Queued));
    }
}
