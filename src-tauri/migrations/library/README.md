Library migrations — applied to library.db on open (D-100: one library; the old workspace.db files are only read by the upgrade, which migrates its copy forward).
Add with: sqlx migrate add <name> --source src-tauri/migrations/library
Append-only. Review with the migration-safety agent before running.
