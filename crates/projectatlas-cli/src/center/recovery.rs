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
        Ok(value) => value,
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
    let mut ambiguous = false;
    let mut matches = views.iter().filter_map(|view| {
        let mut elements = view["elements"].as_array()?.iter().filter(|node| {
            let source = &node["source"];
            if source["path"] != item.path || !source["resource"].is_null() {
                return false;
            }
            let binding = &node["binding"];
            match &item.reference {
                MemoryReference::File { .. } => binding["status"] == "Verified file",
                MemoryReference::Symbol { name, .. } if source["symbol"] == name.as_str() => {
                    if binding["status"] == "Ambiguous symbol" || binding["unique"] == false {
                        ambiguous = true;
                    }
                    binding["status"] == "Verified declaration" && binding["unique"] == true
                }
                _ => false,
            }
        });
        let element = elements.next()?;
        if elements.next().is_some() {
            ambiguous = true;
            return None;
        }
        Some((view, element))
    });
    let Some((view, element)) = matches.next() else {
        return if ambiguous {
            MemoryArchitecture::Ambiguous
        } else {
            MemoryArchitecture::Unresolved
        };
    };
    let explanation = &view["explanation"];
    let specification = explanation["specification"]
        .as_str()
        .filter(|_| explanation["binding"]["status"] == "Verified file")
        .and_then(|path| path.to_owned().try_into().ok());
    MemoryArchitecture::Mapped {
        view: view["id"].as_str().unwrap_or_default().to_owned(),
        element: element["id"].as_str().unwrap_or_default().to_owned(),
        other_views: matches.count(),
        specification,
    }
}
