use std::fmt;

use shared_kernel::{UseCaseError, clock};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use crate::enterprise::value_objects::text::{self, MIN_YEAR, TITLE};

#[derive(Clone, PartialEq, Eq)]
pub struct FollowUpData {
    pub contact_id: Uuid,
    pub deal_id: Option<Uuid>,
    /// None after the departure of who was in charge.
    pub assignee_id: Option<Uuid>,
    pub action: String,
    pub due_on: Date,
    pub due_time: Option<Time>,
}

impl FollowUpData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if self.due_on.year() < MIN_YEAR {
            return Err(UseCaseError::validation(
                "due_on",
                "Informe uma data válida.",
            ));
        }
        let action = text::required(
            "action",
            self.action,
            TITLE,
            "Escreva o que precisa ser feito.",
        )?;
        Ok(Self { action, ..self })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct FollowUp {
    id: Uuid,
    workspace_id: Uuid,
    completed_at: Option<OffsetDateTime>,
    data: FollowUpData,
}

impl FollowUp {
    pub fn new(workspace_id: Uuid, data: FollowUpData) -> Result<Self, UseCaseError> {
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id,
            completed_at: None,
            data: data.validated()?,
        })
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        completed_at: Option<OffsetDateTime>,
        data: FollowUpData,
    ) -> Self {
        Self {
            id,
            workspace_id,
            completed_at,
            data,
        }
    }

    pub fn updated(&self, data: FollowUpData) -> Result<Self, UseCaseError> {
        self.require_open()?;
        Ok(Self {
            data: data.validated()?,
            ..self.clone()
        })
    }

    pub fn completed(&self, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        self.require_open()?;
        Ok(Self {
            completed_at: Some(now),
            ..self.clone()
        })
    }

    pub fn require_open(&self) -> Result<(), UseCaseError> {
        match self.completed_at {
            None => Ok(()),
            Some(_) => Err(UseCaseError::Conflict("follow_up".into())),
        }
    }

    #[cfg(test)]
    pub fn is_late(&self, now: OffsetDateTime) -> bool {
        let (today, minute) = business_minute(now);
        self.data.due_on < today
            || (self.data.due_on == today && self.data.due_time.is_some_and(|time| time < minute))
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn completed_at(&self) -> Option<OffsetDateTime> {
        self.completed_at
    }

    pub fn data(&self) -> &FollowUpData {
        &self.data
    }
}

pub fn business_minute(now: OffsetDateTime) -> (Date, Time) {
    let now = clock::business_time(now);
    (now.date(), now.time().truncate_to_minute())
}

impl fmt::Debug for FollowUp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "FollowUp({}, ..)", self.id)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime, time};

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-23 01:30:59 UTC);

    fn follow_up(due_on: Date, due_time: Option<Time>) -> Result<FollowUp, UseCaseError> {
        let data = FollowUpData {
            contact_id: Uuid::now_v7(),
            deal_id: None,
            assignee_id: Some(Uuid::now_v7()),
            action: " Ligar ".into(),
            due_on,
            due_time,
        };
        FollowUp::new(Uuid::now_v7(), data)
    }

    #[test]
    fn it_is_late_once_its_minute_passes_or_without_a_time_on_the_next_day() {
        for (due_on, due_time, late) in [
            (date!(2026 - 12 - 21), None, true),
            (date!(2026 - 12 - 21), Some(time!(23:59)), true),
            (date!(2026 - 12 - 22), None, false),
            (date!(2026 - 12 - 22), Some(time!(22:29)), true),
            (date!(2026 - 12 - 22), Some(time!(22:30)), false),
            (date!(2026 - 12 - 23), Some(time!(00:00)), false),
        ] {
            let follow_up = follow_up(due_on, due_time).unwrap();
            assert_eq!(follow_up.is_late(NOW), late, "{due_on} {due_time:?}");
        }
    }

    #[test]
    fn the_action_is_one_line_of_up_to_200_characters_and_hidden_in_debug() {
        let valid = follow_up(date!(2026 - 12 - 22), None).unwrap();
        assert_eq!(valid.data().action, "Ligar");
        assert!(!format!("{valid:?}").contains("Ligar"));
        for (action, accepted) in [
            ("ã".repeat(200), true),
            ("a".repeat(201), false),
            (" ".into(), false),
            ("a\nb".into(), false),
        ] {
            let result = valid.updated(FollowUpData {
                action,
                ..valid.data().clone()
            });
            assert_eq!(result.is_ok(), accepted);
            if let Err(error) = result {
                assert_eq!(error.body().error.field.as_deref(), Some("action"));
            }
        }
        let error = follow_up(date!(1899 - 12 - 31), None).unwrap_err();
        assert_eq!(error.body().error.field.as_deref(), Some("due_on"));
    }

    #[test]
    fn a_completed_one_no_longer_changes() {
        let done = follow_up(date!(2026 - 12 - 22), None)
            .unwrap()
            .completed(NOW)
            .unwrap();
        for result in [done.completed(NOW), done.updated(done.data().clone())] {
            assert!(matches!(result, Err(UseCaseError::Conflict(_))));
        }
    }
}
