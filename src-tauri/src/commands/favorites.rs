use crate::{AppState, error::AppError};
use tauri::State;
use xaga_core::favorites::{FavoritePlacement, FavoriteTarget, Favorites};

#[tauri::command]
pub async fn list_favorites(state: State<'_, AppState>) -> Result<Favorites, AppError> {
    Ok(Favorites::read_visible(&state.library_path()).await?)
}

#[tauri::command]
pub async fn set_favorite(
    target: FavoriteTarget,
    favorited: bool,
    placement: Option<FavoritePlacement>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let target = target.normalized()?;
    // A Smart Folder and its favorite are created and removed together.
    if matches!(target, FavoriteTarget::SmartFolder { .. }) {
        return Err(xaga_core::favorites::FavoritesError::InvalidTarget.into());
    }
    let writer = super::require_writer(&state)?;
    if let Some(placement) = placement {
        writer
            .set_favorite_with_placement(target.clone(), favorited, Some(placement))
            .await?;
    } else {
        writer.set_favorite(target.clone(), favorited).await?;
    }
    let entity = match &target {
        FavoriteTarget::Entry { id } => Some((id.clone(), xaga_core::types::Kind::Entry)),
        FavoriteTarget::Feed { id } => Some((id.clone(), xaga_core::types::Kind::Feed)),
        FavoriteTarget::Topic { id } => Some((id.clone(), xaga_core::types::Kind::Topic)),
        FavoriteTarget::Site { .. }
        | FavoriteTarget::SmartFolder { .. }
        | FavoriteTarget::Tag { .. }
        | FavoriteTarget::History { .. } => None,
    };
    if let Some((id, kind)) = entity {
        state.enqueue(
            xaga_core::embeddings::Tier::Interactive,
            xaga_core::embeddings::Message::UpdateState {
                entity: xaga_core::embeddings::EntityRef::new(id, kind),
                state: xaga_core::embeddings::StatePatch {
                    is_favorite: Some(favorited),
                    ..Default::default()
                },
            },
        );
    }
    crate::events::emit_domain(
        &app,
        xaga_core::events::DomainEvent::FavoriteChanged(xaga_core::events::FavoriteStatusChange {
            target,
            favorited,
        }),
    );
    Ok(())
}

#[tauri::command]
pub async fn organize_favorites(
    edit: xaga_core::favorites::FavoriteEdit,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    super::require_writer(&state)?
        .organize_favorites(edit.clone())
        .await?;
    crate::events::emit_domain(
        &app,
        xaga_core::events::DomainEvent::FavoritesOrganized(edit),
    );
    Ok(())
}
