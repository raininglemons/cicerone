use rune::Env;

const FRAGMENTS: &str = r#"{
  "changeHead": "bca6a98c828e5f865b5557d30b65a1534a7483c0",
  "fragments": [{
    "key": "f1",
    "sectionId": "transport-rename",
    "path": "src/net/transport.ts",
    "patch": "diff --git a/src/net/transport.ts b/src/net/transport.ts\n--- a/src/net/transport.ts\n+++ b/src/net/transport.ts\n@@ -8,3 +8,2 @@\n-export async function openConnection(endpoint: string) {\n-  const socket = await dial(endpoint);\n+export async function openTransport(endpoint: string) {\n   return dial(endpoint);\n",
    "lineKeys": ["k1", "k2", "k3"],
    "alsoIn": []
  }]
}"#;

fn node<'a>(tree: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    if tree["key"] == key {
        return Some(tree);
    }
    tree["children"]
        .as_array()?
        .iter()
        .find_map(|child| node(child, key))
}

fn checked(rt: &rune::Runtime<cicerone_app::State>, key: &str) -> bool {
    let tree = rt.accessibility_json();
    let node = node(&tree, key).unwrap_or_else(|| panic!("{key} is not in the accessibility tree"));
    node["states"]
        .as_array()
        .is_some_and(|states| states.iter().any(|s| s == "checked"))
}

#[test]
fn a_click_on_read_ticks_and_collapses_the_fragment() {
    let dir = std::env::temp_dir().join(format!("cicerone-skeleton-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("fragments.json"), FRAGMENTS).unwrap();
    let mut rt = cicerone_app::app(dir).headless_runtime((1440.0, 900.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let added = "added line 8: export async function openTransport(endpoint: string) {";
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.label.as_deref() == Some(added))
    );
    assert!(!checked(&rt, "read-0"));

    let (x, y) = rt
        .find("df0/inner/read-0")
        .expect("the fragment's Read tick");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }

    assert!(checked(&rt, "read-0"));
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.label.as_deref() == Some(added))
    );
}
