//! Optional links from already admitted memory references to the Center.
//! No authoring, host session, or second source inventory is needed.

use super::architecture;
use crate::{AtlasStore, CliError, IndexWorkControl, IndexWorkStage};
use projectatlas_core::memory::{
    MemoryArchitecture, MemoryNavigation, MemoryRecoveryPage, MemoryReference,
};
use projectatlas_service::{ServiceError, memory::MemoryOutput};
use serde_json::Value;

/// Derive links from the same open read snapshot as memory recovery. Budget
/// overflow drops enrichment before any original evidence or continuation.
pub(crate) fn guide_memory(
    store: &AtlasStore,
    control: &IndexWorkControl,
    page: &mut MemoryRecoveryPage,
    bytes: u32,
    output: MemoryOutput,
) -> Result<(), CliError> {
    if !page.navigation.iter().any(|row| row.architecture.is_some()) {
        return Ok(());
    }
    // A catalog read can fail independently of an admitted memory read.
    let mut batch = projectatlas_db::SymbolBatchRead::default();
    let catalog = match architecture::resolve_with_declarations(store, control, &mut batch) {
        Ok(value) => value.value,
        Err(CliError::InvalidInput(_) | CliError::VerificationIncomplete(_)) => Value::Null,
        Err(error) => return Err(error),
    };
    control.check(IndexWorkStage::ScanFinalization)?;
    let views = catalog["model"]["views"].as_array();
    for item in page
        .navigation
        .iter_mut()
        .filter(|row| row.architecture.is_some())
    {
        let mut link = views.map_or(MemoryArchitecture::Unavailable, |rows| route(rows, item));
        if matches!(link, MemoryArchitecture::Mapped { .. })
            && matches!(item.reference, MemoryReference::Symbol { .. })
        {
            match projectatlas_service::memory::memory_declaration_matches(
                store,
                &batch,
                &item.reference,
                control,
            ) {
                Ok(true) => {}
                Ok(false) => link = MemoryArchitecture::Unresolved,
                Err(ServiceError::ResourceLimit { .. }) => link = MemoryArchitecture::Unavailable,
                Err(error) => return Err(error.into()),
            }
        }
        item.architecture = Some(link);
    }
    if output.render(page)?.len() >= bytes as usize {
        // The reserved not_evaluated state is longer in both wire formats.
        for state in page
            .navigation
            .iter_mut()
            .filter_map(|row| row.architecture.as_mut())
        {
            *state = MemoryArchitecture::OutputLimit;
        }
    }
    Ok(())
}

/// A file reference never implies a particular declaration. Several distinct
/// views may intentionally illustrate one declaration at different levels.
fn route(views: &[Value], item: &MemoryNavigation) -> MemoryArchitecture {
    let symbol = match &item.reference {
        MemoryReference::File { .. } => None,
        MemoryReference::Symbol { name, .. } => Some(name.as_str()),
        _ => return MemoryArchitecture::Unresolved,
    };
    let (targets, ambiguous) = architecture::locate(views, &item.path, symbol);
    let Some(target) = targets.first() else {
        return if ambiguous {
            MemoryArchitecture::Ambiguous
        } else {
            MemoryArchitecture::Unresolved
        };
    };
    MemoryArchitecture::Mapped {
        view: target.view.to_owned(),
        element: target.node.to_owned(),
        other_views: targets.len() - 1,
        specification: target
            .specification
            .and_then(|path| path.to_owned().try_into().ok()),
    }
}
