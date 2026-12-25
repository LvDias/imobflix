use std::fmt::Write;

use customers::{
    AcceptLoss, AcceptPropertyLoss, AcceptedLoss, FileState, LostFiles, LostFilesUseCase,
    LostPropertyFilesUseCase, LostReason,
};
use shared_kernel::clock;
use time::OffsetDateTime;
use uuid::Uuid;

const USAGE: &str = "usage:\n  \
    lost-files show <departure_id> <contact_id>\n  \
    lost-files accept <departure_id> <contact_id> --decided-by <name> --reason lost|by-hand --file <id> [--file <id>]\n  \
    lost-files accept <departure_id> <contact_id> --decided-by <name> --reason lost|by-hand --arrived <how many>\n  \
    lost-files undo <decision_id>\n  \
    lost-property-files show <departure_id> <property_id>\n  \
    lost-property-files accept <departure_id> <property_id> --decided-by <name> --reason lost|by-hand --file <id> [--file <id>]\n  \
    lost-property-files undo <decision_id>";

fn id(text: &str) -> Result<Uuid, String> {
    text.parse()
        .map_err(|_| format!("{text} is not an id\n{USAGE}"))
}

fn state(state: FileState) -> &'static str {
    match state {
        FileState::Whole => "ok",
        FileState::Missing => "missing",
        FileState::Changed => "changed",
        FileState::Unread => "unread",
    }
}

fn instant(at: OffsetDateTime) -> String {
    let day = clock::business_date(at);
    let time = clock::business_time(at);
    format!("{day} {:02}:{:02}", time.hour(), time.minute())
}

/// Ids and states, never a name.
pub async fn run(
    args: &[String],
    files: &LostFilesUseCase,
    now: OffsetDateTime,
) -> Result<String, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["show", departure_id, contact_id] => show(files, id(departure_id)?, id(contact_id)?).await,
        ["accept", departure_id, contact_id, ref rest @ ..] => {
            let body = accepted(id(departure_id)?, id(contact_id)?, rest)?;
            let done = files.accept(body, now).await;
            Ok(decided(&done.map_err(|error| error.to_string())?))
        }
        ["undo", loss_id] => {
            let undone = files.undo(id(loss_id)?, now).await;
            undone.map_err(|error| error.to_string())?;
            Ok("undone".into())
        }
        _ => Err(USAGE.into()),
    }
}

/// The same, of a property that left with its broker.
pub async fn run_of_property(
    args: &[String],
    files: &LostPropertyFilesUseCase,
    now: OffsetDateTime,
) -> Result<String, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["show", departure_id, property_id] => {
            show_of_property(files, id(departure_id)?, id(property_id)?).await
        }
        ["accept", departure_id, property_id, ref rest @ ..] => {
            let body = accepted(id(departure_id)?, id(property_id)?, rest)?;
            let LostFiles::These(file_ids) = body.files else {
                return Err(USAGE.into());
            };
            let body = AcceptPropertyLoss {
                departure_id: body.departure_id,
                property_id: body.contact_id,
                file_ids,
                reason: body.reason,
                decided_by: body.decided_by,
            };
            let done = files.accept(body, now).await;
            Ok(decided(&done.map_err(|error| error.to_string())?))
        }
        ["undo", loss_id] => {
            let undone = files.undo(id(loss_id)?, now).await;
            undone.map_err(|error| error.to_string())?;
            Ok("undone".into())
        }
        _ => Err(USAGE.into()),
    }
}

async fn show_of_property(
    files: &LostPropertyFilesUseCase,
    departure_id: Uuid,
    property_id: Uuid,
) -> Result<String, String> {
    let found = files.show(departure_id, property_id).await;
    let found = found.map_err(|error| error.to_string())?;
    let mut text = format!("{} files\n", found.files.len());
    for file in &found.files {
        let width = file.width.map(|width| format!(" {width}"));
        let outside = file.outside.map_or("not copied yet", state);
        let _ = writeln!(
            text,
            "{} {}{} outside {outside}, original {}",
            file.file_id,
            file.kind,
            width.unwrap_or_default(),
            state(file.original)
        );
    }
    for loss in &found.losses {
        let at = instant(loss.decided_at);
        let _ = writeln!(text, "decision {} on {}, {at}", loss.id, loss.file_id);
    }
    Ok(text)
}

fn decided(done: &AcceptedLoss) -> String {
    let mut text = String::new();
    for id in &done.ids {
        let _ = writeln!(text, "decision {id}");
    }
    let from = instant(done.holds_from);
    let _ = write!(
        text,
        "nothing was erased. It holds from {from} in São Paulo on"
    );
    if !done.was_told {
        text.push_str("\nTHE E-MAIL OF THE ALERT WAS NOT SENT: tell who decides yourself");
    }
    text
}

async fn show(
    files: &LostFilesUseCase,
    departure_id: Uuid,
    contact_id: Uuid,
) -> Result<String, String> {
    let found = files.show(departure_id, contact_id).await;
    let found = found.map_err(|error| error.to_string())?;
    let mut text = match found.arrived_without {
        Some(missing) => format!("arrived without {missing} files\n"),
        None => format!("waits with {} files\n", found.files.len()),
    };
    for file in &found.files {
        let id = file.document_id;
        let original = state(file.original);
        let _ = match found.arrived_without {
            Some(_) => writeln!(
                text,
                "{id} original {original}, with the name of a missing one"
            ),
            None => writeln!(
                text,
                "{id} outside {}, original {original}",
                state(file.outside)
            ),
        };
    }
    for loss in &found.losses {
        let what = loss
            .document_id
            .map_or_else(|| format!("{} files", loss.files), |id| id.to_string());
        let at = instant(loss.decided_at);
        let _ = writeln!(text, "decision {} on {what}, {at}", loss.id);
    }
    Ok(text)
}

fn accepted(departure_id: Uuid, contact_id: Uuid, rest: &[&str]) -> Result<AcceptLoss, String> {
    let (mut decided_by, mut reason, mut arrived) = (None, None, None);
    let mut ids = Vec::new();
    for option in rest.chunks(2) {
        let is_new = match *option {
            ["--decided-by", name] => decided_by.replace(name.to_owned()).is_none(),
            ["--reason", "lost"] => reason.replace(LostReason::Lost).is_none(),
            ["--reason", "by-hand"] => reason.replace(LostReason::ByHand).is_none(),
            ["--arrived", files] => {
                let files: usize = files.parse().map_err(|_| USAGE)?;
                arrived.replace(files).is_none()
            }
            ["--file", file] => {
                ids.push(id(file)?);
                true
            }
            _ => false,
        };
        if !is_new {
            return Err(USAGE.into());
        }
    }
    let files = match arrived {
        Some(files) if ids.is_empty() => LostFiles::Arrived(files),
        None if !ids.is_empty() => LostFiles::These(ids),
        _ => return Err(USAGE.into()),
    };
    let (Some(decided_by), Some(reason)) = (decided_by, reason) else {
        return Err(USAGE.into());
    };
    Ok(AcceptLoss {
        departure_id,
        contact_id,
        files,
        reason,
        decided_by,
    })
}
