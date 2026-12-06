//! Writes the TypeScript API types to `packages/shared-types/src/index.ts`.
//! Run with `npm run gen:types` (or `cargo run --bin export-types` from apps/backend).

use finance_backend::models::{typescript_bindings, TYPESCRIPT_BINDINGS_PATH};

fn main() -> std::io::Result<()> {
    std::fs::write(TYPESCRIPT_BINDINGS_PATH, typescript_bindings())?;
    println!("Wrote {TYPESCRIPT_BINDINGS_PATH}");
    Ok(())
}
