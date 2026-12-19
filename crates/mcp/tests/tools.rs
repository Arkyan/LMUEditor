//! The MCP tools seen by a real MCP client over HTTP, on the BMW template (skipped without it),
//! and the bridge's answer when the editor is closed.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use lmueditor_core::Project;
use lmueditor_core::compose::{Composite, default_visibility};
use lmueditor_core::pieces::Pieces;
use lmueditor_core::pins::Pin;
use lmueditor_core::profile;
use lmueditor_mcp::tools::Remote;
use lmueditor_mcp::{ProjectState, View};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult, ClientConfig};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};

fn bmw() -> Option<PathBuf> {
    let p = std::env::var_os("LMU_BMW_PSD")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../reference/LiveryTemplates/Template_GT3_BMWM4LMGT3_2025.psd")
        });
    p.is_file().then_some(p)
}

fn text(r: &CallToolResult) -> String {
    r.content
        .iter()
        .find_map(|c| c.as_text().map(|t| t.text.clone()))
        .unwrap_or_default()
}

fn json_of(r: &CallToolResult) -> Value {
    serde_json::from_str(&text(r)).unwrap_or(Value::Null)
}

#[tokio::test]
async fn bridge_reports_closed_editor() {
    // Nothing listens on this port.
    let remote = Remote::new(lmueditor_mcp::url(1));
    let r = remote.call("list_pins", json!({})).await;
    assert_eq!(r.is_error, Some(true));
    assert_eq!(json_of(&r)["error"], "editor_not_running");
}

#[tokio::test(flavor = "multi_thread")]
async fn tools_over_http_on_the_bmw() {
    let Some(path) = bmw() else {
        eprintln!("skipped: BMW template not found");
        return;
    };
    let shared = lmueditor_mcp::shared();
    // Port 0: any free port.
    let server = lmueditor_mcp::serve_http(shared.clone(), 0).unwrap();
    let url = format!("http://{}/mcp", server.addr);
    let client = ClientConfig::default()
        .serve(StreamableHttpClientTransport::from_config(
            StreamableHttpClientTransportConfig::with_uri(url),
        ))
        .await
        .unwrap();
    let call = |name: &'static str, args: Value| {
        let mut params = CallToolRequestParams::new(name);
        if let Value::Object(m) = args {
            params = params.with_arguments(m);
        }
        client.call_tool(params)
    };

    // Seven tools, and no project yet.
    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "add_layer",
            "add_remarks",
            "draw",
            "export",
            "fill_piece",
            "fit_layer",
            "folder",
            "get_project",
            "get_selection",
            "get_view",
            "list_annotations",
            "list_layers",
            "list_livery_layers",
            "list_logos",
            "list_palettes",
            "list_pins",
            "list_remarks",
            "piece_edge",
            "probe",
            "remove_annotations",
            "remove_layer",
            "remove_remarks",
            "render_region",
            "save_logo",
            "save_palette",
            "set_template_layers",
            "split_base",
            "update_layer",
            "view_logos"
        ]
    );
    let r = call("get_project", json!({})).await.unwrap();
    assert_eq!(json_of(&r)["error"], "no_project");

    // Open the BMW as the editor does, with a pin and a selection.
    let project = Project::open(&path).unwrap();
    let composite =
        Composite::new(&project.cache, 4096, default_visibility(project.layers())).unwrap();
    let pieces = Pieces::load(&project.cache, 4096).unwrap();
    let prof = profile::find(&path, std::path::Path::new("none")).unwrap();
    shared.write().unwrap().project = Some(ProjectState {
        psd_path: path.clone(),
        size: 4096,
        cache: project.cache.clone(),
        composite: Arc::new(RwLock::new(composite)),
        pieces: Some(Arc::new(pieces)),
        profile: prof,
        pins: vec![Pin {
            id: "p1".into(),
            x: 446,
            y: 3135,
            piece: Some(38),
            comment: "emblème elf ici, sous l'antibrouillard".into(),
            created: "2026-11-30T11:05:00+01:00".into(),
        }],
        selection: Some(84),
        view: Some(View {
            x0: 0,
            y0: 0,
            x1: 4096,
            y1: 4096,
            zoom: 0.2,
        }),
        livery: None,
        livery_materials: None,
        document: None,
    });

    let p = json_of(&call("get_project", json!({})).await.unwrap());
    assert_eq!(p["axis2"], 5318);
    assert_eq!(p["piece_count"], 125);
    assert_eq!(p["layer_count"], 125);
    assert_eq!(p["car_profile"], "BMW M4 LMGT3");
    assert!(p["livery"].is_null());
    assert!(p["livery_project"].is_null());

    let pins = json_of(&call("list_pins", json!({})).await.unwrap());
    assert_eq!(pins[0]["id"], "p1");
    assert_eq!(pins[0]["piece"], 38);
    assert_eq!(pins[0]["x"], 446);

    let sel = json_of(&call("get_selection", json!({})).await.unwrap());
    assert_eq!(sel["piece"], 84);
    assert_eq!(sel["mirror"], 59);
    assert_eq!(sel["bbox"], json!([1320, 2272, 3478, 3908]));
    assert_eq!(sel["profile_name"], "Toit + flanc gauche");

    let probe = json_of(&call("probe", json!({"x": 3913, "y": 3040})).await.unwrap());
    assert_eq!(probe["piece"], 93);
    assert_eq!(probe["mirror_point"], json!([3913, 2278]));
    let probe = json_of(&call("probe", json!({"x": 1590, "y": 3588})).await.unwrap());
    let layers: Vec<u64> = probe["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["index"].as_u64().unwrap())
        .collect();
    assert_eq!(layers, [95, 0]);

    let fia = json_of(
        &call("list_layers", json!({"name_filter": "fia"}))
            .await
            .unwrap(),
    );
    assert_eq!(fia.as_array().unwrap().len(), 3);
    assert_eq!(fia[0]["role"], json!(["fia_aco"]));

    let view = json_of(&call("get_view", json!({})).await.unwrap());
    assert_eq!(view["x1"], 4096);

    let img = call(
        "render_region",
        json!({"x0": 300, "y0": 3000, "x1": 700, "y1": 3300, "overlays": ["pins", "pieces"], "max_size": 200}),
    )
    .await
    .unwrap();
    assert_ne!(img.is_error, Some(true), "{}", text(&img));
    let png = img
        .content
        .iter()
        .find_map(|c| c.as_image().map(|i| i.data.clone()))
        .expect("an image");
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(png)
        .unwrap();
    let decoded = image::load_from_memory(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (200, 150));

    // A livery shown over the template: its region map replaces the template's materials.
    if let Some(p) = shared.write().unwrap().project.as_mut() {
        p.livery = Some(PathBuf::from("C:/liveries/raccoon/customskin.tga"));
        p.livery_materials = Some(Arc::new(vec![3; 4096 * 4096]));
        p.document = Some(lmueditor_mcp::Document {
            name: "Raccoon".into(),
            dir: PathBuf::from("C:/liveries/raccoon"),
            layers: Vec::new(),
            folders: Vec::new(),
            annotations: Vec::new(),
            remarks: Vec::new(),
        });
    }
    let p = json_of(&call("get_project", json!({})).await.unwrap());
    assert!(p["livery"].as_str().unwrap().ends_with("customskin.tga"));
    assert_eq!(p["livery_project"]["name"], "Raccoon");
    let probe = json_of(&call("probe", json!({"x": 3913, "y": 3040})).await.unwrap());
    assert_eq!(probe["material"], "sticker");
    let sel = json_of(&call("get_selection", json!({})).await.unwrap());
    assert_eq!(sel["material_shares"]["sticker"], 1.0);
    assert_eq!(sel["material_shares"]["paint"], 0.0);

    let bad = call(
        "render_region",
        json!({"x0": 10, "y0": 10, "x1": 5, "y1": 20}),
    )
    .await
    .unwrap();
    assert_eq!(json_of(&bad)["error"], "bad_region");
    client.cancel().await.unwrap();
}

/// The changes go to the editor as commands; it answers them on its frame.
#[tokio::test(flavor = "multi_thread")]
async fn changes_are_handed_to_the_editor() {
    let Some(path) = bmw() else {
        return;
    };
    let shared = lmueditor_mcp::shared();
    let server = lmueditor_mcp::serve_http(shared.clone(), 0).unwrap();
    let client = ClientConfig::default()
        .serve(StreamableHttpClientTransport::from_config(
            StreamableHttpClientTransportConfig::with_uri(format!("http://{}/mcp", server.addr)),
        ))
        .await
        .unwrap();
    let call = |name: &'static str, args: Value| {
        let mut params = CallToolRequestParams::new(name);
        if let Value::Object(m) = args {
            params = params.with_arguments(m);
        }
        client.call_tool(params)
    };
    let fill = json!({"piece": 84, "color": "#c8202c"});
    assert_eq!(
        json_of(&call("fill_piece", fill.clone()).await.unwrap())["error"],
        "no_project"
    );

    // A template alone: changes are refused, they only go into a livery.
    let project = Project::open(&path).unwrap();
    let composite =
        Composite::new(&project.cache, 4096, default_visibility(project.layers())).unwrap();
    shared.write().unwrap().project = Some(ProjectState {
        psd_path: path.clone(),
        size: 4096,
        cache: project.cache.clone(),
        composite: Arc::new(RwLock::new(composite)),
        pieces: None,
        profile: None,
        pins: Vec::new(),
        selection: None,
        view: None,
        livery: None,
        livery_materials: None,
        document: None,
    });
    assert_eq!(
        json_of(&call("fill_piece", fill.clone()).await.unwrap())["error"],
        "no_livery"
    );

    // A livery: a stand-in for the editor answers each command, woken by the waker.
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let mut s = shared.write().unwrap();
        s.project.as_mut().unwrap().document = Some(lmueditor_mcp::Document {
            name: "Raccoon".into(),
            dir: PathBuf::from("C:/liveries/raccoon"),
            layers: Vec::new(),
            folders: Vec::new(),
            annotations: Vec::new(),
            remarks: Vec::new(),
        });
        let w = woken.clone();
        s.waker = Some(Arc::new(move || {
            w.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));
    }
    let editor = {
        let shared = shared.clone();
        std::thread::spawn(move || {
            for _ in 0..200 {
                let commands = std::mem::take(&mut shared.write().unwrap().commands);
                for c in commands {
                    let answer = if c.tool == "remove_layer" {
                        Err("no layer 9".to_owned())
                    } else {
                        Ok(json!({"tool": c.tool, "args": c.args}))
                    };
                    let _ = c.reply.send(answer);
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        })
    };
    let r = json_of(&call("fill_piece", fill).await.unwrap());
    assert_eq!(r["tool"], "fill_piece");
    assert_eq!(r["args"]["piece"], 84);
    let r = json_of(
        &call(
            "add_layer",
            json!({"type": "text", "text": "RACCOON", "rotation": -90}),
        )
        .await
        .unwrap(),
    );
    assert_eq!(r["args"]["type"], "text");
    assert_eq!(r["args"]["rotation"], -90.0);
    let r = json_of(
        &call("update_layer", json!({"id": 2, "x": 100}))
            .await
            .unwrap(),
    );
    assert_eq!(
        (r["args"]["id"].clone(), r["args"]["x"].clone()),
        (json!(2), json!(100.0))
    );
    let r = call("remove_layer", json!({"id": 9})).await.unwrap();
    assert_eq!(r.is_error, Some(true));
    assert_eq!(json_of(&r)["error"], "rejected");
    assert!(woken.load(std::sync::atomic::Ordering::SeqCst) >= 4);
    let listed = json_of(&call("list_livery_layers", json!({})).await.unwrap());
    assert_eq!(listed["livery"], "Raccoon");
    client.cancel().await.unwrap();
    editor.join().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_logo_library_over_http() {
    let root = std::env::temp_dir().join(format!("lmueditor-mcp-logos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let lib = root.join("Logos");
    let shared = lmueditor_mcp::shared();
    shared.write().unwrap().logos_dir = Some(lib.clone());
    let server = lmueditor_mcp::serve_http(shared.clone(), 0).unwrap();
    let url = format!("http://{}/mcp", server.addr);
    let client = ClientConfig::default()
        .serve(StreamableHttpClientTransport::from_config(
            StreamableHttpClientTransportConfig::with_uri(url),
        ))
        .await
        .unwrap();
    let call = |name: &'static str, args: Value| {
        let mut params = CallToolRequestParams::new(name);
        if let Value::Object(m) = args {
            params = params.with_arguments(m);
        }
        client.call_tool(params)
    };
    // Every tool is there, with no template open.
    let tools = client.list_all_tools().await.unwrap();
    let mut names: Vec<_> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    for t in [
        "list_logos",
        "view_logos",
        "save_logo",
        "list_annotations",
        "draw",
    ] {
        assert!(names.iter().any(|n| n == t), "{t} missing: {names:?}");
    }

    let svg = root.join("total.svg");
    std::fs::write(
        &svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#e00000"/></svg>"##,
    )
    .unwrap();
    let saved = call(
        "save_logo",
        json!({"file": svg, "name": "TotalEnergies", "category": "Sponsors"}),
    )
    .await
    .unwrap();
    assert_eq!(json_of(&saved)["category"], "Sponsors", "{}", text(&saved));
    let list = json_of(&call("list_logos", json!({"query": "total"})).await.unwrap());
    assert_eq!(list["logos"][0]["name"], "TotalEnergies");
    assert_eq!(list["logos"][0]["vector"], true);
    assert_eq!(list["categories"], json!(["Sponsors"]));
    // Seen as an image.
    let seen = call("view_logos", json!({"names": ["totalenergies"]}))
        .await
        .unwrap();
    assert!(seen.content.iter().any(|c| c.as_image().is_some()));
    let none = call("view_logos", json!({"names": ["Shell"]}))
        .await
        .unwrap();
    assert_eq!(json_of(&none)["error"], "no_logo");
    // Palettes are kept next to the logos, for every livery.
    let saved = call(
        "save_palette",
        json!({"name": "Équipe", "colors": [{"color": "#0055A4", "name": "Bleu"}, {"color": "#FFFFFF"}]}),
    )
    .await
    .unwrap();
    assert_eq!(json_of(&saved)["saved"], true, "{}", text(&saved));
    let list = json_of(&call("list_palettes", json!({})).await.unwrap());
    assert_eq!(list["palettes"][0]["name"], "Équipe");
    assert_eq!(list["palettes"][0]["colors"][0]["color"], "#0055A4");
    assert_eq!(list["palettes"][0]["colors"][0]["name"], "Bleu");
    // No colour: the palette goes.
    call("save_palette", json!({"name": "equipe", "colors": []}))
        .await
        .unwrap();
    let list = json_of(&call("list_palettes", json!({})).await.unwrap());
    assert_eq!(list["palettes"], json!([]));
    let _ = std::fs::remove_dir_all(&root);
}
