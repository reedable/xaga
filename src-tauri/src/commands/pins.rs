use crate::{AppState, error::AppError};
use tauri::State;
use xaga_core::pins::{PinPlacement, PinTarget, Pins};

#[tauri::command]
pub async fn list_pins(state: State<'_, AppState>) -> Result<Pins, AppError> {
    Ok(Pins::read_visible(&state.library_path()).await?)
}

#[tauri::command]
pub async fn set_pin(
    target: PinTarget,
    pinned: bool,
    placement: Option<PinPlacement>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let target = target.normalized()?;
    // A Smart Folder and its shortcut are created and removed together.
    if matches!(target, PinTarget::SmartFolder { .. }) {
        return Err(xaga_core::pins::PinsError::InvalidTarget.into());
    }
    let writer = super::require_writer(&state)?;
    if let Some(placement) = placement {
        writer
            .set_pin_with_placement(target.clone(), pinned, Some(placement))
            .await?;
    } else {
        writer.set_pin(target.clone(), pinned).await?;
    }
    let entity = match &target {
        PinTarget::Entry { id } => Some((id.clone(), xaga_core::types::Kind::Entry)),
        PinTarget::Feed { id } => Some((id.clone(), xaga_core::types::Kind::Feed)),
        PinTarget::Topic { id } => Some((id.clone(), xaga_core::types::Kind::Topic)),
        PinTarget::Site { .. }
        | PinTarget::SmartFolder { .. }
        | PinTarget::Tag { .. }
        | PinTarget::History { .. } => None,
    };
    if let Some((id, kind)) = entity {
        state.enqueue(
            xaga_core::embeddings::Tier::Interactive,
            xaga_core::embeddings::Message::SyncState {
                entity: xaga_core::embeddings::EntityRef::new(id, kind),
                state: xaga_core::embeddings::StatePatch {
                    is_pinned: Some(pinned),
                    ..Default::default()
                },
            },
        );
    }
    crate::events::emit_domain(
        &app,
        xaga_core::events::DomainEvent::PinChanged { target, pinned },
    );
    Ok(())
}

#[tauri::command]
pub async fn organize_pins(
    edit: xaga_core::pins::PinEdit,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    super::require_writer(&state)?
        .organize_pins(edit.clone())
        .await?;
    crate::events::emit_domain(&app, xaga_core::events::DomainEvent::PinsOrganized(edit));
    Ok(())
}
