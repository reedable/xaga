use crate::{AppState, error::AppError};
use tauri::State;
use xaga_core::{
    favorites::{FavoritePlacement, FavoriteTarget, Favorites},
    query::folders::{self, FolderCounts},
    types::ListEntity,
};

#[tauri::command]
pub async fn list_favorites(
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Favorites, AppError> {
    Ok(Favorites::read_visible(&state.library_path()).await?)
}

/// The counts of every folder in Favorites.
#[tauri::command]
pub async fn count_folders(
    as_of: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<FolderCounts>, AppError> {
    let index = state.open_index().await?;
    let library = state.library_path();
    let writer = state.writer();
    let read = index.read(|db| async {
        folders::count_folders(&library, db, &as_of, writer.as_ref())
            .await
            .map_err(|_| AppError::Message("Cannot count the folders in Favorites.".into()))
    });
    read.await
}

#[tauri::command]
pub async fn list_folder_entities(
    id: String,
    entity_filter: Option<String>,
    as_of: String,
    _library: crate::library_switch::LibraryUse,
    state: State<'_, AppState>,
) -> Result<Vec<ListEntity>, AppError> {
    let filter = super::parse_entity_filter(entity_filter)?;
    let index = state.open_index().await?;
    let library = state.library_path();
    let writer = state.writer();
    let read = index.read(|db| async {
        folders::list_folder_entities(&library, db, &id, filter, &as_of, writer.as_ref())
            .await
            .map_err(|_| AppError::Message("Cannot list the folder.".into()))
    });
    read.await
}

#[tauri::command]
pub async fn set_favorite(
    target: FavoriteTarget,
    favorited: bool,
    placement: Option<FavoritePlacement>,
    app: tauri::AppHandle,
    _library: crate::library_switch::LibraryUse,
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
    _library: crate::library_switch::LibraryUse,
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
