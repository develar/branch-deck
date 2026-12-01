## MODIFIED Requirements

### Requirement: Writes through the backend: The defaults of the fields Rust reads are Rust's alone

The defaults of the fields Rust reads (the app's prefix, the zoom, the sync on focus, the system title bar) MUST be
Rust's alone: the page takes them from the bindings (`APP_SETTINGS_DEFAULTS`), so a value the page sends back as its
default is the one Rust and `brd` read as the default too.

#### Scenario: A field Rust reads back at its default
- **WHEN** the page sends a field Rust reads back as its default
- **THEN** the value is the default of Rust, taken from the bindings (`APP_SETTINGS_DEFAULTS`), the one Rust and `brd` read as the default too
  [@test] src/stores/settings/appSettings.test.ts (`takes the defaults of the fields Rust reads from Rust, so a value back at its default means the same to both`)
  [@test] src-tauri/src/bindings_test.rs (`the_bindings_are_what_the_export_writes`)

## REMOVED Requirements

### Requirement: Landing: Safe Push on All repositories switches the new Patronus API

**Reason**: Patronus has the new API on in production: Branch Deck and brd ask only it, the switch is gone; a settings
file of before loses `patronusNewApi` on its load
(`crates/app-settings/src/file_test.rs`, `the_switch_of_the_new_patronus_api_of_a_file_of_before_is_dropped_by_the_load_and_the_next_save`)

**Migration**: `Load on Patronus: The progress of the running checks is asked only with open details` and `Starting a
Safe Push or a Dry Run: A list names the profile` of `branch/patronus`
