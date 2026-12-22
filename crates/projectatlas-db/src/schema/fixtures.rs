//! Project fresh test databases onto predecessor layouts for storage and CLI tests.

use rusqlite::Connection;

/// Remove the worktree identity extension and subsequent authored memory
/// tables when projecting a fresh fixture onto a released predecessor.
pub(crate) fn drop_worktree_native_identity_schema(
    connection: &Connection,
) -> rusqlite::Result<()> {
    drop_memory_atlas_schema(connection)?;
    connection.execute_batch(
        "DROP INDEX IF EXISTS idx_worktree_registrations_active_native_administrative_directory;
         DROP INDEX IF EXISTS idx_worktree_registrations_active_native_root;
         ALTER TABLE worktree_registrations DROP COLUMN git_common_directory_identity;
         ALTER TABLE worktree_registrations DROP COLUMN git_administrative_directory_identity;
         ALTER TABLE worktree_registrations DROP COLUMN last_root_identity;",
    )
}

/// Project a fresh fixture onto the schema before Memory Atlas existed.
pub(crate) fn drop_memory_atlas_schema(connection: &Connection) -> rusqlite::Result<()> {
    drop_review_schema(connection)?;
    connection.execute_batch(
        "DROP TABLE IF EXISTS memory_atlas_handoffs;
         DROP TABLE IF EXISTS memory_atlas_checkpoints;
         DROP TABLE IF EXISTS memory_atlas_assignments;
         DROP TABLE IF EXISTS memory_atlas_facts;
         DROP TABLE IF EXISTS memory_atlas_state;",
    )
}

/// Leave the Memory Atlas and other authored state intact for a review migration.
pub(crate) fn drop_review_schema(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "DROP TABLE IF EXISTS architecture_steering;
         DROP TABLE IF EXISTS architecture_inputs;
         DROP TABLE IF EXISTS architecture_impact;
         DROP TABLE IF EXISTS architecture_reviews;",
    )
}
