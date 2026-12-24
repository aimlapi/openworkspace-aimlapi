//! Pictures of the whole client: `ows_shell::testing::screens` says how to ask for them.

#[path = "../src/apps.rs"]
mod apps;

#[test]
#[ignore = "takes pictures of the places a file names"]
fn of_a_list() {
    ows_shell::testing::screens(apps::all);
}
