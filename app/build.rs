use std::{env, fs, path::Path};

use typify::{TypeSpace, TypeSpaceSettings};

fn main() {
    let schema = "../core/schema/cicerone.schema.json";
    println!("cargo:rerun-if-changed={schema}");
    let root = serde_json::from_str::<schemars::schema::RootSchema>(
        &fs::read_to_string(schema).expect("read the core's JSON Schema"),
    )
    .expect("parse the core's JSON Schema");
    let mut settings = TypeSpaceSettings::default();
    settings.map_typespace_settings(|s| {
        s.with_map_type(typify::typespace::settings::ContainerType::btree_map())
    });
    let mut types = TypeSpace::new(&settings);
    types
        .add_root_schema(root)
        .expect("typify the core's JSON Schema");
    let file = syn::parse2::<syn::File>(types.to_stream().expect("render the types"))
        .expect("generated types parse");
    let out = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("schema.rs");
    fs::write(out, prettyplease::unparse(&file)).expect("write schema.rs");
}
