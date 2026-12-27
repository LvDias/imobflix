use serde_json::Value;
use shared_kernel::UseCaseError;

use crate::enterprise::entities::PreviousLook;
use crate::enterprise::value_objects::{Accent, Look};

/// It goes up only when an old look could be read wrong.
const LOOK_FORMAT: u32 = 1;

pub fn store_look(look: &Look) -> Result<Value, UseCaseError> {
    let mut stored = serde_json::to_value(look)
        .map_err(|error| UseCaseError::Internal(format!("a look of a site: {error}")))?;
    stored["format"] = LOOK_FORMAT.into();
    Ok(stored)
}

/// With the colour: of the look of before, and of a template.
pub fn store_previous(previous: &PreviousLook) -> Result<Value, UseCaseError> {
    let mut stored = store_look(&previous.look)?;
    stored["accent"] = previous.accent.as_str().into();
    Ok(stored)
}

/// `None` for one of a later version of the product.
pub fn read_look(mut stored: Value) -> Option<Look> {
    let format = stored.as_object_mut()?.remove("format")?;
    let look: Look = serde_json::from_value(stored.clone()).ok()?;
    // `deny_unknown_fields` does not see the ones of a block or a picture without fields of its own.
    let is_whole = serde_json::to_value(&look).is_ok_and(|known| known == stored);
    (format == LOOK_FORMAT && is_whole && look.is_sound()).then_some(look)
}

pub fn read_previous(mut stored: Value) -> Option<PreviousLook> {
    let accent = stored.as_object_mut()?.remove("accent")?;
    Some(PreviousLook {
        accent: Accent::parse(accent.as_str()?)?,
        look: read_look(stored)?,
    })
}
