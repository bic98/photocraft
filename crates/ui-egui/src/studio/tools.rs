//! The tools PAULGA Studio runs in this program. Each one is a thin face on registered commands,
//! so Studio can do nothing the command interface cannot, and every change is an ordinary undo
//! step.
//!
//! [`call`] is the single entry: the control method `studio.tool` and the command of the same
//! name both go through it, with the same checks.

use base64::Engine as _;
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;

/// What a tool does to the document; Studio asks its operator before a `Change`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Change,
    /// Runs a multi-step script Studio sent. Only with the authorization Studio's bridge puts on
    /// that one request ([`authorize`]), never from a parameter.
    Script,
}

pub struct Tool {
    pub name: &'static str,
    pub access: Access,
    pub domain: &'static str,
    pub risk: &'static str,
    pub description: &'static str,
    /// The parameters as JSON Schema properties: `(name, type, description)`.
    pub params: &'static [(&'static str, &'static str, &'static str)],
}

const fn read(name: &'static str, domain: &'static str, description: &'static str, params: &'static [(&'static str, &'static str, &'static str)]) -> Tool {
    Tool { name, access: Access::Read, domain, risk: "low", description, params }
}

const fn change(
    name: &'static str,
    domain: &'static str,
    risk: &'static str,
    description: &'static str,
    params: &'static [(&'static str, &'static str, &'static str)],
) -> Tool {
    Tool { name, access: Access::Change, domain, risk, description, params }
}

/// Every tool, in the order `get-capabilities` lists them. Studio's allowlist for this program
/// names exactly these.
pub const TOOLS: &[Tool] = &[
    read("get-capabilities", "system", "List the tools PAULGA Photo runs for PAULGA Studio.", &[]),
    read("get-context", "document", "The open documents and the active one: name, path, size in pixels, colour mode, bit depth, resolution, layer count.", &[]),
    read("inspect-document", "document", "Full active document state as JSON: layer tree, history, selection, active layer and canvas size.", &[]),
    read("get-selection", "object", "The selected layers (ids and names), the active layer, and whether a pixel selection exists.", &[]),
    read(
        "query-buckets",
        "layer",
        "The document's layers as buckets, top to bottom: id `layer:<id>`, name, whether shown, and kind, opacity, blend mode and group in `meta`.",
        &[],
    ),
    read(
        "list-commands",
        "system",
        "PAULGA Photo's command catalog for `run-command`: id, label and the JSON parameters each takes.",
        &[
            ("filter", "string", "Only commands whose id, label or keywords contain this text."),
            ("limit", "integer", "Most commands returned (default 60, at most 5000)."),
        ],
    ),
    read(
        "capture-view",
        "view",
        "A PNG of the document: the part the window shows, the whole document, or what is selected alone.",
        &[
            (
                "mode",
                "string",
                "`current` (default), `whole`, or `selection`: the area a pixel selection encloses, else the selected layers alone, cropped to their pixels.",
            ),
            ("longEdgePx", "integer", "Long edge in pixels, 256 to 8192 (default 2560). The picture is never larger than the document."),
        ],
    ),
    change(
        "new-document",
        "document",
        "medium",
        "Create a new document (defaults: 1920x1080 RGB 8-bit).",
        &[
            ("width", "integer", "Width in pixels."),
            ("height", "integer", "Height in pixels."),
            ("resolution", "number", "PPI resolution (default 72)."),
            ("name", "string", "Optional document name."),
            ("background", "string", "Background fill: `white`, `black`, `transparent`, or `#rrggbb`."),
        ],
    ),
    change(
        "open-document",
        "document",
        "medium",
        "Open an image or document file (.png, .jpg, .webp, .psd, .pcraft, etc.) from disk.",
        &[("path", "string", "Absolute file path to open.")],
    ),
    change(
        "save-document",
        "document",
        "medium",
        "Save or export the active document to a file path (.pcraft, .png, .jpg, .webp, .psd, .pdf, etc.).",
        &[("path", "string", "Destination file path (optional when saving an already-saved document)."), ("quality", "number", "JPEG quality, 0 to 12.")],
    ),
    change(
        "place-image",
        "object",
        "medium",
        "Place an image file from disk onto the active document as an embedded (or linked) layer.",
        &[
            ("path", "string", "Absolute path to the image file (.png, .jpg, .webp, .svg, .psd, etc.)."),
            ("scale", "number", "Optional scale percentage."),
            ("fit", "boolean", "Fit image within the canvas."),
            ("center", "array", "Optional [x, y] center in document pixels."),
            ("linked", "boolean", "Place as linked Smart Object instead of embedded (default false)."),
        ],
    ),
    change(
        "select",
        "object",
        "low",
        "Select layers by id/name, select a pixel rectangle, select all, or clear pixel selection.",
        &[
            ("layer", "string", "Layer id or name to select."),
            ("ids", "array", "Layer ids (or `layer:<id>`) to select."),
            ("rect", "array", "Pixel selection rectangle [x, y, width, height]."),
            ("all", "boolean", "Select all pixels."),
            ("clear", "boolean", "Clear pixel selection."),
        ],
    ),
    change(
        "create-layer",
        "layer",
        "low",
        "Create a new pixel layer, group, or solid-color fill layer. A fill layer given a name, opacity or blend mode takes two undo steps.",
        &[
            ("kind", "string", "`pixel` (default), `group`, or `solidColor`."),
            ("name", "string", "Optional layer name."),
            ("color", "string", "Optional fill color `#rrggbb` for `solidColor`."),
            ("opacity", "number", "Optional opacity (0..100)."),
            ("blend", "string", "Optional blend mode name."),
        ],
    ),
    change(
        "delete-layers",
        "layer",
        "medium",
        "Delete the active layer or specified layer id.",
        &[("layer", "string", "Optional layer id or name to delete (default: active layer).")],
    ),
    change(
        "set-layer-props",
        "layer",
        "low",
        "Update a layer's properties: name, visibility, opacity, fill opacity, blend mode, or lock.",
        &[
            ("layer", "string", "Optional layer id or name (default: active layer)."),
            ("name", "string", "New layer name."),
            ("visible", "boolean", "Show or hide the layer."),
            ("opacity", "number", "Opacity (0..100)."),
            ("fill", "number", "Fill opacity (0..100)."),
            ("blend", "string", "Blend mode."),
            ("locked", "boolean", "Lock or unlock the layer."),
        ],
    ),
    change(
        "transform-layer",
        "object",
        "medium",
        "Move, scale or rotate a layer, about its center.",
        &[
            ("layer", "string", "Optional layer id or name."),
            ("dx", "number", "Horizontal offset in pixels."),
            ("dy", "number", "Vertical offset in pixels."),
            ("scaleX", "number", "Horizontal scale in percent (100 keeps the size); 10 or less is a factor, so 1.5 is 150 percent."),
            ("scaleY", "number", "Vertical scale, as `scaleX`."),
            ("rotation", "number", "Rotation in degrees, clockwise."),
        ],
    ),
    change(
        "add-text",
        "object",
        "low",
        "Create a new text layer at [x, y] with content, font size, and color.",
        &[
            ("text", "string", "Text content."),
            ("x", "number", "X position in document pixels."),
            ("y", "number", "Y position in document pixels."),
            ("size", "number", "Font size in points/pixels."),
            ("color", "string", "Text color `#rrggbb`."),
            ("font", "string", "Optional font family name."),
        ],
    ),
    change(
        "apply-filter",
        "object",
        "medium",
        "Apply any PAULGA Photo filter command (e.g. `filter.blur.gaussianBlur`, `filter.sharpen.unsharpMask`).",
        &[("filter", "string", "Filter command id (with or without `filter.` prefix)."), ("params", "object", "Filter parameters.")],
    ),
    change(
        "apply-adjustment",
        "object",
        "medium",
        "Apply an image adjustment or create an adjustment layer (e.g. `brightnessContrast`, `levels`, `curves`, `hueSaturation`).",
        &[
            ("adjustment", "string", "Adjustment command id or short name (e.g. `curves`, `image.adjustments.levels`)."),
            ("asLayer", "boolean", "Create a non-destructive adjustment layer instead of destructive edit (default false)."),
            ("params", "object", "Adjustment parameters."),
        ],
    ),
    change(
        "run-command",
        "system",
        "high",
        "Run one PAULGA Photo command with JSON parameters (see `list-commands`). Never opens a dialog. Commands that run scripts, actions or plug-ins, or quit the program, are refused.",
        &[("command", "string", "Command id, e.g. `layer.new.layer`, `filter.blur.gaussianBlur`."), ("params", "object", "The command's parameters.")],
    ),
    change(
        "run-batch",
        "system",
        "high",
        "Run an ordered list of PAULGA Photo commands in one call: `steps` [{command, params}].",
        &[("steps", "array", "Array of `{command, params}` objects to execute in sequence.")],
    ),
    change("undo", "system", "medium", "Undo the last change, or the last `count` changes.", &[("count", "integer", "Steps to undo (default 1).")]),
    change("redo", "system", "medium", "Redo the last undone change, or the last `count` changes.", &[("count", "integer", "Steps to redo (default 1).")]),
    change(
        "apply-layer-visibility",
        "layer",
        "low",
        "Show or hide layers: `states` [{name, visible}] (a layer's name, or its bucket id `layer:<id>` as `id`), or `showAll: true`.",
        &[("states", "array", "[{name, visible}] for each layer to change."), ("showAll", "boolean", "Show every layer, before `states`.")],
    ),
    read(
        "export-selected-mesh",
        "object",
        "Export the active document as a textured 2D quad in a PAULGA Send Mode mesh bundle.",
        &[("bundleFilePath", "string", "Optional file path to write the bundle JSON to.")],
    ),
    change(
        "import-mesh-bundle",
        "object",
        "medium",
        "Import a PAULGA Send Mode mesh bundle (curves, meshes, images) as embedded layers.",
        &[
            ("bundle", "object", "Inline Send Mode bundle JSON."),
            ("bundleFilePath", "string", "Path to a Send Mode bundle JSON file."),
            ("bundleFilePaths", "array", "Chunked Send Mode bundle JSON file paths."),
        ],
    ),
    Tool {
        name: "execute-script",
        access: Access::Script,
        domain: "system",
        risk: "high",
        description: "Run a multi-step PAULGA Photo automation script (JSON `steps`: `[{command, params}]`, or `code` with one `command {json}` per line). Rolls back all steps on failure. Needs script execution switched on for PAULGA Photo in PAULGA Studio.",
        params: &[
            ("code", "string", "Script source: JSON array of `{command, params}` steps or newline-separated `command {json}` lines (at most 16000 chars)."),
            ("steps", "array", "Alternative to `code`: array of `{command, params}` steps."),
        ],
    },
];

/// Commands `run-command` does not run: they play actions (many commands the request does not
/// spell out, also from files), run scripts on events, or end the session.
const REFUSED: &[&str] = &[
    "actions.play",
    "actions.load",
    "actions.replace",
    "file.automate.batch",
    "file.automate.createDroplet",
    "file.automate.runDroplet",
    "file.scripts.browse",
    "file.scripts.scriptEventsManager",
    "file.exit",
    "app.quit",
    "studio.tool",
    "studio.connect",
    "studio.disconnect",
    "studio.open",
];

/// Plug-in commands (`plugin.install`, `plugin.run`, `plugin.filter.<id>`, …) run or bring in
/// code; listing the installed ones does not.
const PLUGIN_PREFIX: &str = "plugin.";
const PLUGIN_LIST: &str = "plugin.list";
/// The commands that add a filter as a layer of its own (`layer.newFilterLayer.blur.gaussianBlur`).
const FILTER_LAYER_PREFIX: &str = "layer.newFilterLayer.";
/// The most commands one list-commands answer holds: more than PAULGA Photo has (1,138 in 0.26.0), so that all can be read.
const MAX_LISTED: u64 = 5000;

/// Preference sections that name scripts to run or plug-ins to load.
const REFUSED_PREFS: &[&str] = &["scriptevents", "plugins"];

const DEFAULT_LONG_EDGE: f64 = 2560.0;
const LONG_EDGE: std::ops::RangeInclusive<f64> = 256.0..=8192.0;
const MAX_UNDO: u64 = 1000;
const MAX_SCRIPT_CHARS: usize = 16_000;
const MAX_BATCH_STEPS: usize = 100;
const MAX_AUTHORIZATION_MS: u64 = 5 * 60 * 1000;

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

/// What `get-capabilities` answers: one descriptor per tool.
pub fn capabilities() -> Value {
    let operations: Vec<Value> = TOOLS
        .iter()
        .map(|tool| {
            let verb = tool.name.replace('-', "_");
            let properties: Map<String, Value> =
                tool.params.iter().map(|(name, kind, description)| (name.to_string(), json!({ "type": kind, "description": description }))).collect();
            json!({
                "toolName": tool.name,
                "action": format!("cad.{verb}"),
                "domain": tool.domain,
                "verb": verb,
                "description": tool.description,
                "risk": tool.risk,
                "access": match tool.access {
                    Access::Read => "read",
                    Access::Change => "change",
                    Access::Script => "script",
                },
                "requiresScriptAuthorization": tool.access == Access::Script,
                "paramSchema": { "type": "object", "properties": properties },
            })
        })
        .collect();
    json!({
        "platform": super::PLATFORM,
        "displayName": super::DISPLAY_NAME,
        "pluginVersion": env!("CARGO_PKG_VERSION"),
        "cadVersion": photocraft_engine::build_info::long_version(),
        "units": "pixels",
        "supportsDocumentFence": true,
        "operations": operations,
    })
}

/// Run the tool `params` names: `{name | toolName, parameters?, expectedRuntimeDocumentId?}`.
///
/// A request meant for another document than the open one is refused before anything runs, and
/// so is a change while the person is in the middle of something ([`super::busy`]).
pub fn call(app: &mut PhotocraftApp, params: &Value) -> Result<Value, String> {
    let name = params.get("name").or_else(|| params.get("toolName")).and_then(Value::as_str).ok_or("missing tool `name`")?;
    let tool = find(name).ok_or_else(|| format!("UNSUPPORTED_TOOL: PAULGA Photo has no tool named `{name}`; get-capabilities lists them"))?;
    let empty = json!({});
    let parameters = match params.get("parameters") {
        None | Some(Value::Null) => &empty,
        Some(p) if p.is_object() => p,
        Some(_) => return Err("tool `parameters` must be an object".into()),
    };
    super::publish(app);
    if let (Some(expected), Some(link)) = (params.get("expectedRuntimeDocumentId").and_then(Value::as_str), &app.studio) {
        let open = link.snapshot().document.runtime_id;
        if open != expected {
            return Err(format!("DOCUMENT_FENCE_MISMATCH: the request was for document {expected}, and PAULGA Photo now shows {open}"));
        }
    }
    if tool.access == Access::Script {
        let open = app.studio.as_ref().map(|link| link.snapshot().document.runtime_id);
        let now = web_time::SystemTime::now().duration_since(web_time::SystemTime::UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        authorize(params, open.as_deref(), now)?;
    }
    if tool.access != Access::Read
        && let Some(why) = super::busy(app)
    {
        return Err(format!("CAD_BUSY: {why} in PAULGA Photo; finish or cancel it first"));
    }
    let result = run(app, tool.name, parameters)?;
    if tool.access != Access::Read {
        // The change did not come from this window: say so where the person looks.
        super::say(app, crate::i18n::fmt(tl!("PAULGA Studio ran {tool}"), &[("tool", tool.name)]));
    }
    Ok(result)
}

fn run(app: &mut PhotocraftApp, name: &str, p: &Value) -> Result<Value, String> {
    match name {
        "get-capabilities" => Ok(capabilities()),
        "get-context" => Ok(context(app)),
        "inspect-document" => inspect(app).map(Value::Object).ok_or_else(|| "NO_DOCUMENT: no document is open in PAULGA Photo".into()),
        "get-selection" => Ok(selection(app)),
        "query-buckets" => Ok(buckets(app)),
        "list-commands" => commands(app, p),
        "capture-view" => capture(app, p),
        "new-document" => run_command_inner(app, "file.new", p.clone()),
        "open-document" => open_document(app, p),
        "save-document" if p.get("path").is_some_and(|path| !path.is_null()) => run_command_inner(app, "file.saveACopy", p.clone()),
        "save-document" => save_own_file(app),
        "place-image" => {
            let cmd = if p.get("linked").and_then(Value::as_bool) == Some(true) { "file.placeLinked" } else { "file.placeEmbedded" };
            let mut params = p.clone();
            take(&mut params, "linked");
            run_command_inner(app, cmd, params)
        }
        "select" => select_tool(app, p),
        "create-layer" => create_layer(app, p),
        "delete-layers" => {
            let params = with_layer_id(app, p)?;
            run_command_inner(app, "layer.delete", params)
        }
        "set-layer-props" => {
            let mut params = with_layer_id(app, p)?;
            percent_to_unit(&mut params, "opacity")?;
            percent_to_unit(&mut params, "fill")?;
            run_command_inner(app, "layer.setProps", params)
        }
        "transform-layer" => transform_layer(app, p),
        "add-text" => run_command_inner(app, "type.create", p.clone()),
        "apply-filter" => apply_filter(app, p),
        "apply-adjustment" => apply_adjustment(app, p),
        "run-command" => run_command(app, p),
        "run-batch" => run_batch(app, p),
        "undo" => undo(app, p),
        "redo" => redo(app, p),
        "apply-layer-visibility" => layer_visibility(app, p),
        "export-selected-mesh" => super::exchange::export_selected_mesh(app, p),
        "import-mesh-bundle" => super::exchange::import_mesh_bundle(app, p),
        "execute-script" => execute_script(app, p),
        other => Err(format!("UNSUPPORTED_TOOL: {other}")),
    }
}

/// Whether the request may run a script: `scriptAuthorization` must be Studio's, for this very
/// request (`requestId`), this connection (`clientId`) and the document that is open (`open`),
/// and not expired.
pub fn authorize(request: &Value, open: Option<&str>, now_unix_ms: u64) -> Result<(), String> {
    let invalid = |why: &str| Err(format!("SCRIPT_AUTHORIZATION_INVALID: {why}"));
    let Some(auth) = request.get("scriptAuthorization").filter(|a| a.is_object()) else {
        return Err("SCRIPT_AUTHORIZATION_REQUIRED: PAULGA Photo runs a script only when PAULGA Studio authorizes that request; switch script execution on for PAULGA Photo in PAULGA Studio".into());
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    if auth.get("enabled") != Some(&Value::Bool(true)) {
        return invalid("it is not enabled");
    }
    let (Some(request_id), Some(client_id), Some(open)) = (text(request, "requestId"), text(request, "clientId"), open) else {
        return invalid("the request does not come from a PAULGA Studio connection");
    };
    if text(auth, "requestId").as_deref() != Some(request_id.as_str()) {
        return invalid("it is for another request");
    }
    if text(auth, "targetClientId").as_deref() != Some(client_id.as_str()) {
        return invalid("it is for another connection");
    }
    if text(auth, "runtimeDocumentId").as_deref() != Some(open) {
        return invalid("it is for another document than the open one");
    }
    match auth.get("expiresAtUnixMs").and_then(Value::as_u64) {
        Some(expires) if expires <= now_unix_ms => Err("SCRIPT_AUTHORIZATION_EXPIRED: the authorization ran out before the script started".into()),
        Some(expires) if expires - now_unix_ms > MAX_AUTHORIZATION_MS => invalid("it lasts longer than five minutes"),
        Some(_) => Ok(()),
        None => invalid("it has no expiry"),
    }
}

/// The active document as `document.inspect` reports it; `None` with no document open.
fn inspect(app: &mut PhotocraftApp) -> Option<Map<String, Value>> {
    app.session.active()?;
    match app.session.execute("document.inspect", json!({})) {
        Ok(Value::Object(document)) => Some(document),
        _ => None,
    }
}

/// Every layer of a `document.inspect` tree, top to bottom, with the group that holds it.
fn flat_layers<'a>(layers: &'a [Value], parent: Option<&'a Value>, depth: u64, out: &mut Vec<(&'a Value, Option<&'a Value>, u64)>) {
    for layer in layers {
        out.push((layer, parent, depth));
        if let Some(children) = layer.get("children").and_then(Value::as_array) {
            flat_layers(children, layer.get("id"), depth + 1, out);
        }
    }
}

fn layers_of(document: &Map<String, Value>) -> Vec<(&Value, Option<&Value>, u64)> {
    let mut out = Vec::new();
    flat_layers(document.get("layers").and_then(Value::as_array).map_or(&[], Vec::as_slice), None, 0, &mut out);
    out
}

fn bucket_id(layer: &Value) -> Value {
    layer.get("id").and_then(Value::as_u64).map_or(Value::Null, |id| json!(format!("layer:{id}")))
}

/// Studio's 모델 작업 layer eye and its "only these" focus: each named layer shown or hidden with
/// Layer › Show Layers / Hide Layers, one history step each. A name matches case-insensitively;
/// `id` takes a bucket id (`layer:<id>`).
fn layer_visibility(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let document = inspect(app).ok_or("NO_DOCUMENT: no document is open in PAULGA Photo")?;
    let layers: Vec<(u64, String, bool)> = layers_of(&document)
        .into_iter()
        .filter_map(|(layer, ..)| Some((layer.get("id")?.as_u64()?, layer.get("name")?.as_str()?.to_string(), layer.get("visible") == Some(&json!(true)))))
        .collect();
    let mut wanted: Vec<(u64, bool)> = Vec::new();
    if p.get("showAll").and_then(Value::as_bool) == Some(true) {
        wanted.extend(layers.iter().map(|(id, ..)| (*id, true)));
    }
    let mut failed = Vec::new();
    for state in p.get("states").and_then(Value::as_array).into_iter().flatten() {
        let Some(visible) = state.get("visible").and_then(Value::as_bool) else {
            return Err("each of `states` needs a layer `name` (or `id`) and a boolean `visible`".into());
        };
        let by_id = state.get("id").and_then(Value::as_str).and_then(|id| id.strip_prefix("layer:")).and_then(|id| id.parse::<u64>().ok());
        let name = state.get("name").and_then(Value::as_str);
        let found = layers.iter().find(|(id, n, _)| by_id == Some(*id) || name.is_some_and(|name| n.eq_ignore_ascii_case(name)));
        match found {
            Some((id, ..)) => {
                wanted.retain(|(w, _)| w != id);
                wanted.push((*id, visible));
            }
            None => failed.push(json!({ "name": name.unwrap_or_default(), "error": "no such layer" })),
        }
    }
    if wanted.is_empty() && failed.is_empty() {
        return Err("apply-layer-visibility needs `states` [{name, visible}] or `showAll: true`".into());
    }
    let (mut changed, mut unchanged) = (0u32, 0u32);
    for (id, visible) in wanted {
        if layers.iter().any(|(l, _, shown)| *l == id && *shown == visible) {
            unchanged += 1;
            continue;
        }
        let command = if visible { "layer.showLayers" } else { "layer.hideLayers" };
        match app.run(command, json!({ "layer": id })) {
            Ok(_) => changed += 1,
            Err(error) => failed.push(json!({ "id": format!("layer:{id}"), "error": error })),
        }
    }
    Ok(json!({ "changed": changed, "unchanged": unchanged, "failed": failed }))
}

fn context(app: &mut PhotocraftApp) -> Value {
    let session = app.session.execute("session.inspect", json!({})).unwrap_or(Value::Null);
    let runtime_id = app.studio.as_ref().map(|link| link.snapshot().document.runtime_id);
    let mut out = json!({
        "platform": super::PLATFORM,
        "cadVersion": photocraft_engine::build_info::long_version(),
        "documents": session.get("documents").cloned().unwrap_or_else(|| json!([])),
        "activeDocument": session.get("active").cloned().unwrap_or(Value::Null),
        "document": Value::Null,
        "runtimeDocumentId": runtime_id,
        "busy": super::busy(app),
    });
    // No document open (the Home screen): the list is empty and `document` stays null.
    if let Some(document) = inspect(app) {
        let layers = layers_of(&document);
        let mut shown = Map::new();
        for key in [
            "name",
            "path",
            "width",
            "height",
            "mode",
            "depth",
            "resolution",
            "revision",
            "canUndo",
            "canRedo",
            "hasSelection",
            "selectionBounds",
            "activeLayer",
        ] {
            shown.insert(key.into(), document.get(key).cloned().unwrap_or(Value::Null));
        }
        shown.insert("units".into(), json!("pixels"));
        shown.insert("layerCount".into(), json!(layers.len()));
        shown.insert("selectedLayerCount".into(), json!(layers.iter().filter(|(layer, ..)| layer["selected"] == true).count()));
        out["document"] = Value::Object(shown);
    }
    out
}

fn selection(app: &mut PhotocraftApp) -> Value {
    let Some(document) = inspect(app) else {
        return json!({ "selectedIds": [], "selectedCount": 0, "selectedLayers": [], "activeLayer": Value::Null, "hasPixelSelection": false, "selectionBounds": Value::Null });
    };
    let selected: Vec<Value> = layers_of(&document)
        .into_iter()
        .filter(|(layer, ..)| layer["selected"] == true)
        .map(
            |(layer, ..)| json!({ "id": layer["id"], "bucketId": bucket_id(layer), "name": layer["name"], "kind": layer["kind"], "visible": layer["visible"] }),
        )
        .collect();
    let ids: Vec<Value> = selected.iter().map(|layer| layer["bucketId"].clone()).collect();
    json!({
        "selectedIds": ids,
        "selectedCount": selected.len(),
        "selectedLayers": selected,
        "activeLayer": document.get("activeLayer").cloned().unwrap_or(Value::Null),
        "hasPixelSelection": document.get("hasSelection").cloned().unwrap_or(json!(false)),
        "selectionBounds": document.get("selectionBounds").cloned().unwrap_or(Value::Null),
    })
}

fn buckets(app: &mut PhotocraftApp) -> Value {
    let document = inspect(app).unwrap_or_default();
    let app = &*app;
    // Each layer's picture as the Layers panel draws it, framed as its Thumbnail Contents says.
    let contents = crate::panels::layers_panel_ui::thumbnail_contents(app);
    let thumbs = app.session.active().map(|st| crate::panels::layers_tree::PhotoThumbs::new(app, &st.doc));
    let out: Vec<Value> = layers_of(&document)
        .into_iter()
        .enumerate()
        .map(|(index, (layer, parent, depth))| {
            let thumbnail =
                thumbs.as_ref().filter(|_| index < THUMBNAIL_LAYERS).zip(layer["id"].as_u64()).and_then(|(thumbs, id)| layer_thumbnail(thumbs, id, contents));
            json!({
                "id": bucket_id(layer),
                "name": layer["name"],
                "kind": "layer",
                "visible": layer["visible"] == true,
                "meta": {
                    "layerId": layer["id"], "layerKind": layer["kind"], "opacity": layer["opacity"], "fill": layer["fill"], "blend": layer["blend"],
                    "selected": layer["selected"], "clipped": layer["clipped"], "hasMask": layer["hasMask"], "bounds": layer["bounds"],
                    "parent": parent.and_then(Value::as_u64).map(|id| format!("layer:{id}")), "depth": depth,
                    "thumbnail": thumbnail,
                },
            })
        })
        .collect();
    json!({ "kinds": ["layer"], "count": out.len(), "buckets": out })
}

/// How many layers get a picture in Studio's layer list; past that the list stays light.
const THUMBNAIL_LAYERS: usize = 200;

/// A layer's picture as the Layers panel draws it, as a small PNG data URL for Studio's layer list
/// (a 16-point cell at twice the pixels); none for a layer the panel draws no picture for (a
/// group, an adjustment, text).
fn layer_thumbnail(thumbs: &crate::panels::layers_tree::PhotoThumbs<'_>, id: u64, contents: craft::layers::ui::thumbs::ThumbContents) -> Option<String> {
    use craft::layers::ui::thumbs::LayerThumb;
    use craft::ui::primitives::{ThumbRender, ThumbRequest, ThumbSource};
    let key = LayerThumb::pixels(photocraft_doc::LayerId(id), contents);
    let ThumbRender::Ready(image) = thumbs.render(&key, &ThumbRequest::for_cell(16.0, 2.0)) else { return None };
    let [width, height] = image.size;
    let pixels: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    let png = photocraft_codecs::Image::from_u8(width as u32, height as u32, photocraft_codecs::ChannelLayout::Rgba, pixels)
        .and_then(|image| photocraft_codecs::encode(&image, photocraft_codecs::Format::Png, &Default::default()))
        .ok()?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

/// Why `run-command` does not run command `id` with `params`; `None` when it may.
fn refusal(id: &str, params: &Value) -> Option<&'static str> {
    let lower = id.to_ascii_lowercase();
    if REFUSED.iter().any(|refused| refused.eq_ignore_ascii_case(&lower)) {
        return Some("it plays actions, runs scripts or ends the session");
    }
    if lower.starts_with(PLUGIN_PREFIX) && lower != PLUGIN_LIST {
        return Some("it installs or runs plug-in code");
    }
    // The same through the preferences: the scripts to run on events, the plug-ins to load.
    if lower == "prefs.set" || lower == "prefs.reset" {
        let section = |path: &str| path.split('.').find(|segment| !segment.is_empty()).map(str::to_ascii_lowercase);
        let named = |path: &str| section(path).is_none_or(|section| REFUSED_PREFS.contains(&section.as_str()));
        let direct = params.get("path").and_then(Value::as_str).is_some_and(named);
        let batch = params.get("values").and_then(Value::as_object).is_some_and(|values| values.keys().any(|path| named(path)));
        if direct || batch {
            return Some("it sets which scripts or plug-ins PAULGA Photo runs");
        }
    }
    None
}

fn commands(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let filter = p.get("filter").and_then(Value::as_str).unwrap_or("").trim();
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(60).clamp(1, MAX_LISTED) as usize;
    let all = app.session.execute("command.list", json!({})).map_err(|e| e.to_string())?;
    let mut matching: Vec<&Value> = all
        .as_array()
        .map(|list| {
            list.iter()
                .filter(|c| c["id"].as_str().is_some_and(|id| refusal(id, &Value::Null).is_none()))
                .filter(|c| filter.is_empty() || photocraft_engine::commands::list_entry_matches(c, filter))
                .collect()
        })
        .unwrap_or_default();
    // A filter layer's command carries the filter's own name and comes before it: the filter itself goes first.
    matching.sort_by_key(|c| c["id"].as_str().is_some_and(|id| id.starts_with(FILTER_LAYER_PREFIX)));
    let listed: Vec<Value> = matching
        .iter()
        .take(limit)
        .map(|c| json!({ "id": c["id"], "label": c["label"], "params": c["params"], "enabled": c["enabled"], "disabledReason": c["disabledReason"] }))
        .collect();
    Ok(json!({ "count": matching.len(), "returned": listed.len(), "commands": listed }))
}

/// The part of the active document the main canvas shows, in document pixels; `None` when the
/// canvas has not been drawn or shows none of the document.
fn visible_rect(app: &PhotocraftApp, bounds: photocraft_geom::Rect) -> Option<photocraft_geom::Rect> {
    let view = crate::canvas::active_view(app)?;
    let corners = [view.rect.left_top(), view.rect.right_top(), view.rect.left_bottom(), view.rect.right_bottom()].map(|corner| view.to_doc(corner));
    let (x0, x1) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| (lo.min(c.x), hi.max(c.x)));
    let (y0, y1) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| (lo.min(c.y), hi.max(c.y)));
    if ![x0, x1, y0, y1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let edge = |v: f64| v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
    let shown = photocraft_geom::Rect::new(edge(x0.floor()), edge(y0.floor()), edge(x1.ceil()), edge(y1.ceil())).intersect(&bounds);
    (!shown.is_empty()).then_some(shown)
}

/// What `capture-view` draws for `"mode": "selection"`: the document to draw and the part of it.
///
/// A pixel selection is an area of the picture: the document as it shows, inside the selection's
/// bounding box. Without one, the selected layers are drawn alone (shown, unclipped, with their
/// effects), cropped to where they can draw.
fn selected_part(state: &photocraft_engine::DocState) -> Result<(std::sync::Arc<photocraft_doc::Document>, photocraft_geom::Rect), String> {
    let document = &state.doc;
    let bounds = document.bounds();
    if let Some(selection) = &document.selection {
        let area = selection.content_bounds().intersect(&bounds);
        return if area.is_empty() { Err("NOTHING_SELECTED: the selection in PAULGA Photo is off the canvas".into()) } else { Ok((document.clone(), area)) };
    }
    let layers: Vec<photocraft_doc::Layer> = photocraft_engine::layer_multi_cmds::top_level(document, state.selected_layers())
        .into_iter()
        .filter_map(|id| document.layer(id))
        .map(|layer| {
            let mut alone = layer.clone();
            alone.visible = true;
            alone.clipped = false;
            alone
        })
        .collect();
    if layers.is_empty() {
        return Err("NOTHING_SELECTED: nothing is selected in PAULGA Photo".into());
    }
    // A layer that may draw anywhere (a Background, a fill layer) covers the canvas.
    let area = layers
        .iter()
        .map(|layer| photocraft_compose::composite_bounds(layer, bounds).unwrap_or(bounds).intersect(&bounds))
        .fold(photocraft_geom::Rect::EMPTY, |a, b| a.union(&b));
    if area.is_empty() {
        return Err("NOTHING_SELECTED: the selected layers in PAULGA Photo have nothing on the canvas".into());
    }
    let mut alone = photocraft_doc::Document::clone(document);
    alone.layers = layers.into();
    Ok((std::sync::Arc::new(alone), area))
}

fn capture(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let mode = match p.get("mode").and_then(Value::as_str).unwrap_or("current") {
        mode @ ("current" | "whole" | "selection") => mode,
        other => return Err(format!("capture-view mode must be `current`, `whole` or `selection`, not `{other}`")),
    };
    let long_edge = p.get("longEdgePx").and_then(Value::as_f64).unwrap_or(DEFAULT_LONG_EDGE).clamp(*LONG_EDGE.start(), *LONG_EDGE.end());
    let state = app.session.active().ok_or("NO_DOCUMENT: no document is open in PAULGA Photo")?;
    let bounds = state.doc.bounds();
    let (document, area) = if mode == "selection" {
        let (document, area) = selected_part(state)?;
        (document, Some(area))
    } else {
        // `current` is the part of the document the window shows, unturned; the whole document when
        // the window shows all of it or has not drawn it yet.
        let area = if mode == "whole" { None } else { visible_rect(app, bounds) }.filter(|area| *area != bounds);
        (state.doc.clone(), area)
    };
    let source = area.unwrap_or(bounds);
    let scale = (long_edge / f64::from(source.width().max(source.height()).max(1))).min(1.0);
    let size = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    let image = photocraft_compose::render_reduced_rect(&document, source, size(source.width()), size(source.height())).to_rgba8();
    let (width, height) = (image.width, image.height);
    let encoded = photocraft_codecs::Image::from_u8(width, height, photocraft_codecs::ChannelLayout::Rgba, image.pixels)
        .and_then(|image| photocraft_codecs::encode(&image, photocraft_codecs::Format::Png, &Default::default()))
        .map_err(|e| format!("CAPTURE_FAILED: {e}"))?;
    let mut shot = json!({
        "image": base64::engine::general_purpose::STANDARD.encode(&encoded),
        "mimeType": "image/png",
        "width": width,
        "height": height,
        "mode": if mode == "selection" { mode } else if area.is_some() { "current" } else { "whole" },
        "sourceRect": [source.x0, source.y0, source.width(), source.height()],
        "documentSize": [bounds.width(), bounds.height()],
    });
    if mode == "selection" {
        // Where the picture came from, in document pixels, for Studio to send its result back to.
        shot["region"] = json!([source.x0, source.y0, source.width(), source.height()]);
        shot["scale"] = json!(f64::from(width) / f64::from(source.width().max(1)));
    }
    Ok(shot)
}

/// Runs a command the window has and the engine does not (File › Open, File › Save). The caller rules out what would
/// make it ask the person something.
fn run_window_command(app: &mut PhotocraftApp, id: &str, params: Value) -> Result<Value, String> {
    if !crate::menus::allows(app, &craft::keymap::CommandRef::new(id)) {
        return Err(format!("CAD_BUSY: {id} is unavailable in PAULGA Photo while a dialog is open"));
    }
    let ctx = app.ctx().clone();
    let previous = std::mem::replace(&mut app.programmatic_playback, true);
    let result = crate::menus::invoke(app, &ctx, id, params);
    app.programmatic_playback = previous;
    Ok(json!({ "command": id, "result": result? }))
}

/// Without a path File › Open shows the file dialog, which nobody asked for here.
fn open_document(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let path = p.get("path").and_then(Value::as_str).filter(|path| !path.trim().is_empty()).ok_or("open-document needs `path`")?;
    // A file that cannot be there fails here: the window would tell the person in an alert, which holds up the next tool.
    if let Err(error) = std::fs::metadata(path) {
        return Err(format!("FILE_NOT_FOUND: {path}: {error}"));
    }
    let opened = run_window_command(app, "file.open", json!({ "path": path }))?;
    // The desktop reads and decodes the file on a worker, and File › Open says so only with the tab it shows: the
    // answer waits for that job, so the document is there for the next tool.
    if let Some(job) = app.jobs.focus.filter(|job| app.jobs.opens.iter().any(|open| open.job == *job)) {
        app.jobs.last_started = Some(job);
    }
    Ok(opened)
}

/// The answer to a tool whose background job ended with `reply`. An open that waits for the person (not enough memory,
/// a damaged file, a colour profile to choose) ends its job with no document open yet: that is not a success.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn job_answer(reply: &Value) -> Value {
    let waits = |key: &str| reply["result"].get(key).is_some_and(|value| !value.is_null() && *value != json!(false));
    if reply["ok"] == true && ["pendingPreflight", "held", "damaged"].into_iter().any(waits) {
        return json!({ "ok": false, "error": "NEEDS_PERSON: PAULGA Photo asks the person a question about this file before it opens" });
    }
    reply.clone()
}

/// Saves the document over its own file, where File › Save would do it without asking the person anything.
fn save_own_file(app: &mut PhotocraftApp) -> Result<Value, String> {
    let state = app.session.active().ok_or("NO_DOCUMENT: no document is open in PAULGA Photo")?;
    let Some(path) = state.file_to_save() else {
        return Err("NEEDS_PATH: the document has no file of its own yet; give save-document a `path`".into());
    };
    if !photocraft_engine::file_cmds::holds_at(&state.doc, path) {
        return Err("NEEDS_PATH: the document's own file cannot keep all of it, layers included; give save-document a `path`, such as a .pcraft file".into());
    }
    if app.own_file_moved_on() {
        return Err("FILE_CHANGED: another program changed the document's file since it was opened; give save-document another `path`".into());
    }
    run_window_command(app, "file.save", json!({}))
}

fn run_command_inner(app: &mut PhotocraftApp, id: &str, params: Value) -> Result<Value, String> {
    if let Some(why) = refusal(id, &params) {
        return Err(format!("COMMAND_REFUSED: PAULGA Studio does not run {id} through run-command: {why}"));
    }
    if photocraft_engine::commands::find(id).is_none() {
        return Err(format!("COMMAND_UNKNOWN: `{id}` is not a command list-commands lists"));
    }
    if !crate::menus::allows(app, &craft::keymap::CommandRef::new(id)) {
        return Err(format!("CAD_BUSY: {id} is unavailable in PAULGA Photo while a dialog is open"));
    }
    crate::type_box_preview::end_drag(app);
    let previous = std::mem::replace(&mut app.programmatic_playback, true);
    let result = app.run(id, params);
    app.programmatic_playback = previous;
    Ok(json!({ "command": id, "result": result? }))
}

fn run_command(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let id = p.get("command").or_else(|| p.get("id")).and_then(Value::as_str).map(str::trim).filter(|c| !c.is_empty()).ok_or("run-command needs `command`")?;
    let params = match p.get("params") {
        None | Some(Value::Null) => json!({}),
        Some(params) if params.is_object() => params.clone(),
        Some(_) => return Err("run-command `params` must be an object".into()),
    };
    run_command_inner(app, id, params)
}

fn select_tool(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    if p.get("clear").and_then(Value::as_bool) == Some(true) {
        return run_command_inner(app, "select.deselect", json!({}));
    }
    if p.get("all").and_then(Value::as_bool) == Some(true) {
        return run_command_inner(app, "select.all", json!({}));
    }
    if let Some(rect) = p.get("rect").and_then(Value::as_array).filter(|a| a.len() == 4) {
        return run_command_inner(app, "select.rect", json!({ "x": rect[0], "y": rect[1], "width": rect[2], "height": rect[3] }));
    }
    if let Some(ids) = p.get("ids").and_then(Value::as_array).filter(|ids| !ids.is_empty()) {
        let layers = ids.iter().map(|id| layer_id(app, id)).collect::<Result<Vec<_>, _>>()?;
        return run_command_inner(app, "layer.select", json!({ "layers": layers }));
    }
    if let Some(layer) = p.get("layer").filter(|layer| !layer.is_null()) {
        let layer = layer_id(app, layer)?;
        return run_command_inner(app, "layer.select", json!({ "layer": layer }));
    }
    Err("select needs `layer`, `ids`, `rect`, `all: true`, or `clear: true`".into())
}

/// Remove `key` from `params` and return its value; `None` when it is missing or null.
fn take(params: &mut Value, key: &str) -> Option<Value> {
    params.as_object_mut()?.remove(key).filter(|value| !value.is_null())
}

/// The layer a tool parameter names: an id, a bucket id (`layer:<id>`) or a layer's name (any case). The engine's
/// commands take the id alone.
fn layer_id(app: &mut PhotocraftApp, layer: &Value) -> Result<u64, String> {
    if let Some(id) = layer.as_u64() {
        return Ok(id);
    }
    let wanted = layer.as_str().map(str::trim).filter(|name| !name.is_empty()).ok_or("a layer is named by its id, `layer:<id>` or its name")?;
    let document = inspect(app).ok_or("NO_DOCUMENT: no document is open in PAULGA Photo")?;
    let layers: Vec<(u64, String)> =
        layers_of(&document).into_iter().filter_map(|(layer, ..)| Some((layer.get("id")?.as_u64()?, layer.get("name")?.as_str()?.to_string()))).collect();
    let named = |same: &dyn Fn(&str) -> bool| layers.iter().find(|(_, name)| same(name)).map(|(id, _)| *id);
    let by_id = wanted.strip_prefix("layer:").unwrap_or(wanted).parse::<u64>().ok().filter(|id| layers.iter().any(|(layer, _)| layer == id));
    named(&|name| name == wanted).or(by_id).or_else(|| named(&|name| name.eq_ignore_ascii_case(wanted))).ok_or_else(|| format!("NO_LAYER: no layer `{wanted}`"))
}

/// `p` with its `layer` as the id the engine's commands take. Without one the command takes the selected layers.
fn with_layer_id(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let mut params = p.clone();
    if let Some(layer) = take(&mut params, "layer") {
        params["layer"] = json!(layer_id(app, &layer)?);
    }
    Ok(params)
}

/// The tools take opacities in percent, the layer commands 0 to 1.
fn percent_to_unit(params: &mut Value, key: &str) -> Result<(), String> {
    if let Some(value) = take(params, key) {
        let percent = value.as_f64().filter(|v| (0.0..=100.0).contains(v)).ok_or_else(|| format!("`{key}` is a percentage, 0 to 100, not {value}"))?;
        params[key] = json!(percent / 100.0);
    }
    Ok(())
}

fn create_layer(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let mut params = p.clone();
    let kind = take(&mut params, "kind");
    match kind.as_ref().map_or(Some("pixel"), Value::as_str) {
        Some("pixel") => {
            percent_to_unit(&mut params, "opacity")?;
            if let Some(blend) = take(&mut params, "blend") {
                params["mode"] = blend;
            }
            run_command_inner(app, "layer.new.layer", params)
        }
        // A group's opacity is a percentage in the command too.
        Some("group") => {
            if let Some(blend) = take(&mut params, "blend") {
                params["mode"] = blend;
            }
            run_command_inner(app, "layer.new.group", params)
        }
        // The fill command takes the colour alone: the rest are properties of the layer it made.
        Some("solidColor" | "fill") => {
            percent_to_unit(&mut params, "opacity")?;
            let mut props = json!({});
            for key in ["name", "opacity", "blend"] {
                if let Some(value) = take(&mut params, key) {
                    props[key] = value;
                }
            }
            let made = run_command_inner(app, "layer.newFillLayer.solidColor", params)?;
            if props.as_object().is_some_and(|props| !props.is_empty()) {
                props["layer"] = made["result"]["layer"].clone();
                run_command_inner(app, "layer.setProps", props)?;
            }
            Ok(made)
        }
        _ => Err(format!("create-layer `kind` is `pixel`, `group` or `solidColor`, not {}", kind.unwrap_or_default())),
    }
}

/// A move alone is Layer › move (whole pixels); a scale or a rotation is one Free Transform.
fn transform_layer(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let mut params = with_layer_id(app, p)?;
    let number = |params: &mut Value, key: &str| match take(params, key) {
        None => Ok(None),
        Some(value) => value.as_f64().map(Some).ok_or_else(|| format!("`{key}` is a number, not {value}")),
    };
    let (dx, dy) = (number(&mut params, "dx")?, number(&mut params, "dy")?);
    let (scale_x, scale_y, rotation) = (number(&mut params, "scaleX")?, number(&mut params, "scaleY")?, number(&mut params, "rotation")?);
    if scale_x.is_none() && scale_y.is_none() && rotation.is_none() {
        if dx.is_none() && dy.is_none() {
            return Err("transform-layer needs `dx`, `dy`, `scaleX`, `scaleY` or `rotation`".into());
        }
        params["dx"] = json!(dx.unwrap_or(0.0).round() as i64);
        params["dy"] = json!(dy.unwrap_or(0.0).round() as i64);
        return run_command_inner(app, "layer.translate", params);
    }
    let percent = |scale: f64| if scale.abs() <= 10.0 { scale * 100.0 } else { scale };
    for (key, value) in [("dx", dx), ("dy", dy), ("scaleX", scale_x.map(percent)), ("scaleY", scale_y.map(percent)), ("rotate", rotation)] {
        if let Some(value) = value {
            params[key] = json!(value);
        }
    }
    run_command_inner(app, "edit.transform", params)
}

fn apply_filter(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let raw = p.get("filter").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("apply-filter needs `filter`")?;
    let id = if raw.starts_with("filter.") { raw.to_string() } else { format!("filter.{raw}") };
    let params = p.get("params").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
    run_command_inner(app, &id, params)
}

fn apply_adjustment(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let raw = p.get("adjustment").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or("apply-adjustment needs `adjustment`")?;
    let as_layer = p.get("asLayer").and_then(Value::as_bool).unwrap_or(false);
    let name = raw.strip_prefix("image.adjustments.").unwrap_or(raw);
    let id = if name.contains('.') {
        name.to_string()
    } else if as_layer {
        format!("layer.newAdjustmentLayer.{name}")
    } else {
        format!("image.adjustments.{name}")
    };
    let params = p.get("params").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
    run_command_inner(app, &id, params)
}

fn parse_script_steps(p: &Value) -> Result<Vec<(String, Value)>, String> {
    if let Some(steps) = p.get("steps").or_else(|| p.get("commands")).and_then(Value::as_array) {
        let mut out = Vec::with_capacity(steps.len());
        for (idx, step) in steps.iter().take(MAX_BATCH_STEPS).enumerate() {
            let cmd = step
                .get("command")
                .or_else(|| step.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("step {idx} needs `command`"))?;
            let params = step.get("params").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
            out.push((cmd.to_string(), params));
        }
        return Ok(out);
    }
    let code = p
        .get("code")
        .or_else(|| p.get("script"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("execute-script needs `code` or `steps`")?;
    if code.chars().count() > MAX_SCRIPT_CHARS {
        return Err(format!("SCRIPT_TOO_LONG: a script is at most {MAX_SCRIPT_CHARS} characters"));
    }
    if code.starts_with('[') {
        let parsed: Value = serde_json::from_str(code).map_err(|e| format!("SCRIPT_PARSE_ERROR: {e}"))?;
        return parse_script_steps(&json!({ "steps": parsed }));
    }
    let mut out = Vec::new();
    for (idx, raw_line) in code.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        if out.len() >= MAX_BATCH_STEPS {
            return Err(format!("SCRIPT_TOO_LONG: at most {MAX_BATCH_STEPS} steps per script"));
        }
        let (cmd, rest) = match line.split_once(char::is_whitespace) {
            Some((c, r)) => (c.trim(), r.trim()),
            None => (line, ""),
        };
        let params =
            if rest.is_empty() { json!({}) } else { serde_json::from_str::<Value>(rest).map_err(|e| format!("SCRIPT_PARSE_ERROR line {}: {e}", idx + 1))? };
        if !params.is_object() {
            return Err(format!("SCRIPT_PARSE_ERROR line {}: params must be a JSON object", idx + 1));
        }
        out.push((cmd.to_string(), params));
    }
    if out.is_empty() {
        return Err("execute-script needs at least one command step".into());
    }
    Ok(out)
}

fn run_batch(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let steps = parse_script_steps(p)?;
    let mut results = Vec::new();
    for (idx, (cmd, params)) in steps.into_iter().enumerate() {
        match run_command_inner(app, &cmd, params) {
            Ok(res) => results.push(res),
            Err(error) => {
                return Ok(json!({ "completed": idx, "failed": { "step": idx, "command": cmd, "error": error }, "results": results }));
            }
        }
    }
    Ok(json!({ "completed": results.len(), "failed": Value::Null, "results": results }))
}

fn execute_script(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let steps = parse_script_steps(p)?;
    let mut results = Vec::new();
    let mut executed = 0u64;
    for (idx, (cmd, params)) in steps.into_iter().enumerate() {
        match run_command_inner(app, &cmd, params) {
            Ok(res) => {
                executed += 1;
                results.push(res);
            }
            Err(error) => {
                let mut undone = 0u64;
                while undone < executed && app.session.is_enabled("edit.undo") {
                    if app.run("edit.undo", json!({})).is_ok() {
                        undone += 1;
                    } else {
                        break;
                    }
                }
                return Err(format!("SCRIPT_FAILED at step {idx} ({cmd}): {error}. Undone {undone} step(s)."));
            }
        }
    }
    Ok(json!({ "completed": results.len(), "results": results, "changed": executed > 0 }))
}

fn undo(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let count = p.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, MAX_UNDO);
    let mut undone = 0;
    while undone < count && app.session.is_enabled("edit.undo") {
        app.run("edit.undo", json!({}))?;
        undone += 1;
    }
    if undone == 0 {
        return Err("NOTHING_TO_UNDO: the document has no change to undo".into());
    }
    Ok(json!({ "undone": undone, "requested": count }))
}

fn redo(app: &mut PhotocraftApp, p: &Value) -> Result<Value, String> {
    let count = p.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, MAX_UNDO);
    let mut redone = 0;
    while redone < count && app.session.is_enabled("edit.redo") {
        app.run("edit.redo", json!({}))?;
        redone += 1;
    }
    if redone == 0 {
        return Err("NOTHING_TO_REDO: the document has no change to redo".into());
    }
    Ok(json!({ "redone": redone, "requested": count }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::Link;
    use photocraft_engine::Session;

    fn app() -> Box<PhotocraftApp> {
        let mut app = PhotocraftApp::new(Session::new(), crate::Services::default());
        app.run("file.new", json!({ "width": 64, "height": 32 })).unwrap();
        app
    }

    /// [`app`] with the desktop's file services: File › Open and File › Save go through them.
    fn app_with_files() -> Box<PhotocraftApp> {
        let mut app = app();
        app.services.import = Some(Box::new(|name, bytes, opts| {
            photocraft_io::import_with_options(name, bytes, opts).map(|r| (r.document, r.warnings)).map_err(|e| e.to_string())
        }));
        app.services.export =
            Some(Box::new(|doc, path, _| photocraft_io::export(doc, path, &Default::default()).map(|r| (r.bytes, r.warnings)).map_err(|e| e.to_string())));
        app.services.write = Some(Box::new(|path, bytes| std::fs::write(path, bytes).map_err(|e| e.to_string())));
        app.services.file_stamp = Some(Box::new(|path| {
            let meta = std::fs::metadata(path).ok()?;
            Some(crate::FileStamp { len: meta.len(), modified: meta.modified().ok() })
        }));
        app
    }

    fn tool(app: &mut PhotocraftApp, name: &str, parameters: Value) -> Result<Value, String> {
        call(app, &json!({ "name": name, "parameters": parameters }))
    }

    fn layer_count(app: &mut PhotocraftApp) -> u64 {
        tool(app, "query-buckets", json!({})).unwrap()["count"].as_u64().unwrap()
    }

    #[test]
    fn every_listed_tool_is_one_the_dispatcher_runs_and_script_requires_authorization() {
        let listed: Vec<String> = capabilities()["operations"].as_array().unwrap().iter().map(|o| o["toolName"].as_str().unwrap().to_string()).collect();
        assert_eq!(listed.len(), TOOLS.len());
        assert!(listed.contains(&"place-image".to_string()));
        assert!(listed.contains(&"execute-script".to_string()));
        let mut app = app();
        for name in &listed {
            let error = tool(&mut app, name, json!({})).err().unwrap_or_default();
            assert!(!error.starts_with("UNSUPPORTED_TOOL"), "{name}: {error}");
        }
        assert!(tool(&mut app, "execute-script", json!({ "code": "layer.new.layer" })).unwrap_err().starts_with("SCRIPT_AUTHORIZATION_REQUIRED"));
        assert!(tool(&mut app, "execute-python", json!({ "code": "1" })).unwrap_err().starts_with("UNSUPPORTED_TOOL"));
    }

    #[test]
    fn a_command_studio_runs_adds_a_layer_and_undoes_like_one_the_person_ran() {
        let mut app = app();
        let before = layer_count(&mut app);
        let made = tool(&mut app, "run-command", json!({ "command": "layer.new.layer", "params": {} })).unwrap();
        assert_eq!(made["command"], "layer.new.layer");
        assert_eq!(layer_count(&mut app), before + 1);
        assert_eq!(tool(&mut app, "undo", json!({})).unwrap()["undone"], 1);
        assert_eq!(layer_count(&mut app), before);
        assert!(
            tool(&mut app, "run-command", json!({ "command": "help.about" })).unwrap_err().starts_with("COMMAND_UNKNOWN"),
            "a window command may open a dialog"
        );
    }

    /// Every parameter the short tools advertise reaches a command that takes it: the engine refuses a name or a range
    /// that is not its own.
    #[test]
    fn the_short_tools_take_every_parameter_they_advertise() {
        fn layer(app: &mut PhotocraftApp, name: &str) -> Value {
            let document = inspect(app).unwrap();
            layers_of(&document).into_iter().find(|(layer, ..)| layer["name"] == name).unwrap_or_else(|| panic!("no layer {name}")).0.clone()
        }
        let near = |value: &Value, wanted: f64| assert!((value.as_f64().unwrap() - wanted).abs() < 1e-3, "{value} is not {wanted}");
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let mut app = app_with_files();
        let app = &mut app;
        tool(app, "new-document", json!({ "width": 40, "height": 30, "resolution": 144, "name": "Board", "background": "#336699" })).unwrap();

        tool(app, "create-layer", json!({ "kind": "pixel", "name": "Paint", "opacity": 50, "blend": "Multiply" })).unwrap();
        near(&layer(app, "Paint")["opacity"], 0.5);
        tool(app, "create-layer", json!({ "kind": "group", "name": "Set", "opacity": 40, "blend": "Multiply" })).unwrap();
        near(&layer(app, "Set")["opacity"], 0.4);
        tool(app, "create-layer", json!({ "kind": "solidColor", "name": "Red", "color": "#ff0000", "opacity": 25, "blend": "Screen" })).unwrap();
        near(&layer(app, "Red")["opacity"], 0.25);
        assert!(tool(app, "create-layer", json!({ "kind": "vector" })).unwrap_err().contains("`kind`"));

        // A layer by its name, its bucket id and its number.
        tool(
            app,
            "set-layer-props",
            json!({ "layer": "red", "name": "Tint", "visible": false, "opacity": 80, "fill": 60, "blend": "Normal", "locked": false }),
        )
        .unwrap();
        let tint = layer(app, "Tint");
        near(&tint["opacity"], 0.8);
        assert_eq!(tint["visible"], false);
        assert!(tool(app, "set-layer-props", json!({ "layer": "Tint", "opacity": 180 })).unwrap_err().contains("0 to 100"));
        assert!(tool(app, "set-layer-props", json!({ "layer": "Nobody", "opacity": 10 })).unwrap_err().starts_with("NO_LAYER"));
        let (paint, set) = (layer(app, "Paint")["id"].as_u64().unwrap(), layer(app, "Set")["id"].as_u64().unwrap());
        tool(app, "select", json!({ "ids": [format!("layer:{paint}"), set] })).unwrap();
        assert_eq!(selection(app)["selectedIds"].as_array().unwrap().len(), 2, "every id is selected");
        tool(app, "select", json!({ "layer": "Paint" })).unwrap();
        assert_eq!(selection(app)["selectedIds"], json!([format!("layer:{paint}")]));

        tool(app, "select", json!({ "rect": [4, 4, 10, 6] })).unwrap();
        app.run("edit.fill", json!({ "contents": "black" })).unwrap();
        tool(app, "select", json!({ "clear": true })).unwrap();
        let bounds = |app: &mut PhotocraftApp| {
            let bounds = layer(app, "Paint")["bounds"].clone();
            (0..4).map(|i| bounds[i].as_f64().unwrap().round() as i64).collect::<Vec<_>>()
        };
        let start = bounds(app);
        tool(app, "transform-layer", json!({ "layer": "Paint", "dx": 3, "dy": 2 })).unwrap();
        assert_eq!(bounds(app)[..2], [start[0] + 3, start[1] + 2]);
        tool(app, "transform-layer", json!({ "layer": format!("layer:{paint}"), "dx": -3, "dy": -2, "scaleX": 2, "scaleY": 200, "rotation": 0 })).unwrap();
        assert_ne!(bounds(app), start, "the layer is scaled");
        assert!(tool(app, "transform-layer", json!({ "layer": "Paint" })).is_err());

        tool(app, "add-text", json!({ "text": "Hi", "x": 5, "y": 20, "size": 8, "color": "#112233" })).unwrap();
        tool(app, "select", json!({ "layer": "Paint" })).unwrap();
        tool(app, "apply-filter", json!({ "filter": "blur.gaussianBlur", "params": { "radius": 1 } })).unwrap();
        tool(app, "apply-filter", json!({ "filter": "filter.sharpen.unsharpMask", "params": {} })).unwrap();
        tool(app, "apply-adjustment", json!({ "adjustment": "image.adjustments.invert" })).unwrap();
        let before = layer_count(app);
        tool(app, "apply-adjustment", json!({ "adjustment": "image.adjustments.levels", "asLayer": true, "params": {} })).unwrap();
        tool(app, "apply-adjustment", json!({ "adjustment": "curves", "asLayer": true })).unwrap();
        assert_eq!(layer_count(app), before + 2, "asLayer makes a layer whichever way the adjustment is named");
        tool(app, "delete-layers", json!({ "layer": "Tint" })).unwrap();
        assert_eq!(layer_count(app), before + 1);

        tool(app, "save-document", json!({ "path": path("board.jpg"), "quality": 10 })).unwrap();
        tool(app, "save-document", json!({ "path": path("board.pcraft") })).unwrap();
        tool(app, "place-image", json!({ "path": path("board.jpg"), "scale": 50, "center": [20, 15], "linked": false })).unwrap();
        tool(app, "place-image", json!({ "path": path("board.jpg"), "fit": true, "linked": true })).unwrap();
        assert_eq!(layer_count(app), before + 3);
        tool(app, "open-document", json!({ "path": path("board.pcraft") })).unwrap();
        assert_eq!(layer_count(app), before + 1);
    }

    /// File › Open and File › Save are the window's commands, not the engine's: the tools reach them, and never by way
    /// of a dialog.
    #[test]
    fn a_document_opens_and_saves_over_its_own_file_without_a_dialog() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("board.pcraft").to_str().unwrap().to_string();
        let mut app = app_with_files();
        assert!(tool(&mut app, "open-document", json!({})).unwrap_err().contains("`path`"));
        assert!(tool(&mut app, "save-document", json!({})).unwrap_err().starts_with("NEEDS_PATH"), "a new document has no file");
        tool(&mut app, "save-document", json!({ "path": path })).unwrap();

        tool(&mut app, "open-document", json!({ "path": path })).unwrap();
        let before = layer_count(&mut app);
        tool(&mut app, "create-layer", json!({ "name": "Added" })).unwrap();
        assert!(app.session.active().unwrap().is_dirty());
        tool(&mut app, "save-document", json!({})).unwrap();
        assert!(!app.session.active().unwrap().is_dirty());
        let mut again = app_with_files();
        tool(&mut again, "open-document", json!({ "path": path })).unwrap();
        assert_eq!(layer_count(&mut again), before + 1, "the file holds the added layer");

        // Another program wrote the file since: saving over it is refused, not asked about.
        std::fs::write(&path, b"another program's").unwrap();
        assert!(tool(&mut app, "save-document", json!({})).unwrap_err().starts_with("FILE_CHANGED"));
        assert_eq!(std::fs::read(&path).unwrap(), b"another program's");

        assert!(tool(&mut app, "open-document", json!({ "path": dir.path().join("none.pcraft").to_str().unwrap() })).is_err());
        assert!(app.framework.dialogs.open_dialogs().is_empty(), "nothing is asked");
    }

    /// An open that waits for the person opened nothing yet; every other end of a job is passed on as it is.
    #[test]
    fn a_file_the_person_is_asked_about_is_not_answered_as_opened() {
        for result in [json!({ "pendingPreflight": 3 }), json!({ "held": 1, "damaged": false }), json!({ "docId": 4, "damaged": true })] {
            let answer = job_answer(&json!({ "ok": true, "result": result }));
            assert!(answer["ok"] == false && answer["error"].as_str().unwrap().starts_with("NEEDS_PERSON"), "{answer}");
        }
        for reply in [json!({ "ok": true, "result": { "docId": 4, "damaged": false } }), json!({ "ok": false, "error": "cancelled" })] {
            assert_eq!(job_answer(&reply), reply);
        }
    }

    #[test]
    fn mesh_bundle_round_trips_canvas_and_imports_cad_curves() {
        let mut src = app();
        let exported = tool(&mut src, "export-selected-mesh", json!({})).unwrap();
        assert_eq!(exported["exportedCount"], 1);
        let bundle = exported["bundle"].clone();
        assert!(bundle["meshes"][0]["material"]["textureDataUrl"].as_str().unwrap().starts_with("data:image/png;base64,"));

        let mut dst = app();
        let before = layer_count(&mut dst);
        let imported = tool(&mut dst, "import-mesh-bundle", json!({ "bundle": bundle })).unwrap();
        assert_eq!(imported["importedCount"], 1);
        assert!(layer_count(&mut dst) > before);

        // Curves from AutoCAD / PAULGA CAD / Vector import as an embedded SVG Smart Object layer.
        let cad_bundle = json!({
            "schemaVersion": "3.1",
            "units": "mm",
            "curves": [{ "id": "c1", "layerName": "Walls", "closed": true, "points": [0,0,0, 100,0,0, 100,50,0, 0,50,0] }],
            "meshes": []
        });
        let before2 = layer_count(&mut dst);
        let imp2 = tool(&mut dst, "import-mesh-bundle", json!({ "bundle": cad_bundle })).unwrap();
        assert_eq!(imp2["importedCount"], 1);
        assert!(layer_count(&mut dst) > before2);
    }

    // Studio's agent transfer compares these counts: two layers sent as one picture answered "1",
    // and the receiver said neither how many it was given nor what it left out.
    #[test]
    fn mesh_exchange_counts_layers_sent_and_what_the_receiver_left_out() {
        let mut src = app();
        tool(&mut src, "run-command", json!({ "command": "layer.new.layer", "params": {} })).unwrap();
        let buckets = tool(&mut src, "query-buckets", json!({})).unwrap();
        let ids: Vec<Value> = buckets["buckets"].as_array().unwrap().iter().map(|b| b["id"].clone()).collect();
        assert!(ids.len() >= 2);
        let both = tool(&mut src, "export-selected-mesh", json!({ "ids": [ids[0], ids[1]] })).unwrap();
        assert_eq!((both["selectedCount"].clone(), both["pictureCount"].clone()), (json!(2), json!(1)));
        // The shared bundle's key: Rhino and the other programs read a mesh's triangles from `faces`.
        assert_eq!(tool(&mut src, "export-selected-mesh", json!({})).unwrap()["bundle"]["meshes"][0]["faces"], json!([0, 1, 2, 0, 2, 3]));
        let one_missing = tool(&mut src, "export-selected-mesh", json!({ "ids": [ids[0], "layer:999999"] })).unwrap();
        assert_eq!((one_missing["selectedCount"].clone(), one_missing["missingLayerCount"].clone()), (json!(1), json!(1)));

        let mut dst = app();
        let triangles: Vec<u32> = (0..5_001u32).flat_map(|_| [0, 1, 2]).collect();
        let bundle = json!({
            "schemaVersion": "3.1", "units": "mm",
            "curves": [{ "points": [0,0,0, 10,0,0] }, { "points": [5,5,0] }],
            "meshes": [{ "vertices": [0,0,0, 10,0,0, 10,10,0], "faces": triangles }],
            "texts": [{ "text": "A", "position": { "x": 0, "y": 0 } }],
        });
        let imported = tool(&mut dst, "import-mesh-bundle", json!({ "bundle": bundle })).unwrap();
        assert_eq!(imported["sourceCount"], 4);
        assert_eq!(imported["importedCount"], 2);
        assert_eq!(imported["skipped"]["byReason"], json!({ "unsupported": 1, "empty": 1 }));
        assert_eq!(imported["skipped"]["piecesByReason"], json!({ "limit": 1 }));
    }

    #[test]
    fn run_command_refuses_code_actions_and_quitting_under_any_spelling() {
        let mut app = app();
        let before = layer_count(&mut app);
        let refused = [
            ("actions.play", json!({ "action": "x" })),
            ("ACTIONS.PLAY", json!({})),
            ("actions.load", json!({ "path": "C:/x.atn" })),
            ("file.automate.batch", json!({})),
            ("file.scripts.browse", json!({ "path": "C:/x.jsx" })),
            ("file.scripts.scriptEventsManager", json!({})),
            ("plugin.install", json!({ "path": "C:/x.wasm" })),
            ("plugin.run", json!({ "id": "x" })),
            ("plugin.filter.org.example", json!({})),
            ("file.exit", json!({})),
            ("studio.disconnect", json!({})),
            ("prefs.set", json!({ "path": "scriptEvents.enabled", "value": true })),
            ("prefs.set", json!({ "values": { "plugIns.folder": "C:/x" } })),
        ];
        for (command, params) in refused {
            let error = tool(&mut app, "run-command", json!({ "command": command, "params": params })).unwrap_err();
            assert!(error.starts_with("COMMAND_REFUSED"), "{command}: {error}");
        }
        assert_eq!(layer_count(&mut app), before);
        let listed = tool(&mut app, "list-commands", json!({ "limit": MAX_LISTED })).unwrap();
        assert_eq!(listed["returned"], listed["count"], "every command can be read");
        let ids: Vec<&str> = listed["commands"].as_array().unwrap().iter().filter_map(|c| c["id"].as_str()).collect();
        assert!(ids.contains(&"layer.new.layer") && ids.contains(&"plugin.list"));
        for id in ["actions.play", "plugin.install", "file.scripts.browse"] {
            assert!(photocraft_engine::commands::find(id).is_some(), "{id} is a command the refusal guards");
            assert!(!ids.contains(&id), "{id} is not offered");
        }
        // A preference that names no script or plug-in is an ordinary command.
        assert_eq!(refusal("prefs.set", &json!({ "path": "general.beepWhenDone", "value": true })), None);
    }

    #[test]
    fn the_command_list_is_filtered_and_limited() {
        let mut app = app();
        let blur = tool(&mut app, "list-commands", json!({ "filter": "gaussian blur" })).unwrap();
        assert_eq!(blur["commands"][0]["id"], "filter.blur.gaussianBlur");
        assert!(blur["commands"][0]["params"].is_string());
        let few = tool(&mut app, "list-commands", json!({ "limit": 3 })).unwrap();
        assert_eq!(few["returned"], 3);
        assert!(few["count"].as_u64().unwrap() > 3);
    }

    #[test]
    fn a_request_for_another_document_changes_nothing() {
        let link = Link::new(true);
        let mut app = app();
        app.studio = Some(link.clone());
        crate::studio::publish(&app);
        let open = link.snapshot().document.runtime_id;
        let before = layer_count(&mut app);
        let add = |expected: &str| json!({ "name": "run-command", "expectedRuntimeDocumentId": expected, "parameters": { "command": "layer.new.layer" } });
        assert!(call(&mut app, &add("someone-else:1")).unwrap_err().starts_with("DOCUMENT_FENCE_MISMATCH"));
        assert_eq!(layer_count(&mut app), before);
        call(&mut app, &add(&open)).unwrap();
        assert_eq!(layer_count(&mut app), before + 1);
        // Another document became the open one: the id the request was written for no longer fits.
        app.run("file.new", json!({ "width": 8, "height": 8 })).unwrap();
        assert!(call(&mut app, &add(&open)).unwrap_err().starts_with("DOCUMENT_FENCE_MISMATCH"));
    }

    #[test]
    fn a_change_waits_while_the_person_is_inside_a_dialog_and_reads_do_not() {
        let mut app = app();
        let ctx = app.ctx().clone();
        let before = layer_count(&mut app);
        crate::menus::invoke(&mut app, &ctx, "help.about", json!({})).unwrap();
        assert!(app.dialog_open());
        let error = tool(&mut app, "run-command", json!({ "command": "layer.new.layer" })).unwrap_err();
        assert!(error.starts_with("CAD_BUSY"), "{error}");
        assert!(tool(&mut app, "undo", json!({})).unwrap_err().starts_with("CAD_BUSY"));
        assert!(tool(&mut app, "get-context", json!({})).is_ok());
        assert_eq!(layer_count(&mut app), before);
        assert!(app.dialog_open(), "the person's dialog is still open");
    }

    #[test]
    fn the_context_names_the_open_document_and_is_empty_without_one() {
        let mut none = PhotocraftApp::new(Session::new(), crate::Services::default());
        let empty = tool(&mut none, "get-context", json!({})).unwrap();
        assert_eq!(empty["document"], Value::Null);
        assert_eq!(empty["documents"], json!([]));
        assert_eq!(tool(&mut none, "query-buckets", json!({})).unwrap()["count"], 0);
        assert_eq!(tool(&mut none, "get-selection", json!({})).unwrap()["selectedCount"], 0);
        assert!(tool(&mut none, "capture-view", json!({})).unwrap_err().starts_with("NO_DOCUMENT"));
        let mut app = app();
        let context = tool(&mut app, "get-context", json!({})).unwrap();
        assert_eq!(context["documents"].as_array().unwrap().len(), 1);
        let document = &context["document"];
        assert_eq!((document["width"].clone(), document["height"].clone()), (json!(64), json!(32)));
        assert!(document["mode"].is_string() && document["name"].is_string());
        assert_eq!(document["layerCount"], layer_count(&mut app));
        assert!(document.get("layers").is_none(), "layers come from query-buckets");
    }

    #[test]
    fn the_selection_names_the_selected_layers_and_a_pixel_selection() {
        let mut app = app();
        let made = tool(&mut app, "run-command", json!({ "command": "layer.new.layer" })).unwrap();
        let layer = made["result"]["layer"].as_u64().unwrap();
        let read = tool(&mut app, "get-selection", json!({})).unwrap();
        assert_eq!(read["selectedIds"], json!([format!("layer:{layer}")]));
        assert_eq!(read["selectedLayers"][0]["id"], layer);
        assert_eq!(read["hasPixelSelection"], false);
        tool(&mut app, "run-command", json!({ "command": "select.rect", "params": { "x": 2, "y": 2, "width": 10, "height": 5 } })).unwrap();
        let read = tool(&mut app, "get-selection", json!({})).unwrap();
        assert_eq!(read["hasPixelSelection"], true);
        assert_eq!(read["selectionBounds"], json!([2, 2, 10, 5]));
        // The bucket with that id is the layer, in a group when it is in one.
        tool(&mut app, "run-command", json!({ "command": "layer.groupLayers" })).unwrap();
        let listed = tool(&mut app, "query-buckets", json!({})).unwrap();
        let bucket = listed["buckets"].as_array().unwrap().iter().find(|b| b["id"] == format!("layer:{layer}")).unwrap().clone();
        assert_eq!((bucket["kind"].clone(), bucket["visible"].clone(), bucket["meta"]["depth"].clone()), (json!("layer"), json!(true), json!(1)));
        assert!(bucket["meta"]["parent"].as_str().is_some_and(|parent| parent.starts_with("layer:")));
        // A pixel layer comes with its picture; the group around it, which the panel draws no
        // picture for, without one.
        assert!(bucket["meta"]["thumbnail"].as_str().is_some_and(|url| url.starts_with("data:image/png;base64,iVBOR")), "{bucket}");
        let group = listed["buckets"].as_array().unwrap().iter().find(|b| bucket["meta"]["parent"] == b["id"]).unwrap();
        assert_eq!(group["meta"]["thumbnail"], Value::Null);
    }

    #[test]
    fn a_capture_is_a_png_no_larger_than_asked_or_than_the_document() {
        let mut app = app();
        let shot = tool(&mut app, "capture-view", json!({ "mode": "whole", "longEdgePx": 256 })).unwrap();
        assert!(shot["image"].as_str().unwrap().starts_with("iVBOR"), "base64 of a PNG");
        assert_eq!((shot["width"].clone(), shot["height"].clone(), shot["mimeType"].clone()), (json!(64), json!(32), json!("image/png")));
        let mut large = PhotocraftApp::new(Session::new(), crate::Services::default());
        large.run("file.new", json!({ "width": 1000, "height": 500 })).unwrap();
        let shot = tool(&mut large, "capture-view", json!({ "longEdgePx": 1 })).unwrap();
        assert_eq!(shot["width"], 256, "the long edge is at least 256");
        assert!(shot["height"].as_u64().unwrap() < 256);
        assert_eq!(shot["mode"], "whole", "no window has drawn the document, so the whole of it is shown");
        assert!(tool(&mut large, "capture-view", json!({ "mode": "sideways" })).is_err());
    }
    /// A new layer filled with `contents` inside `[x, y, width, height]`, left selected with no
    /// pixel selection.
    fn filled_layer(app: &mut PhotocraftApp, contents: &str, [x, y, width, height]: [i32; 4]) -> photocraft_doc::LayerId {
        let layer = app.run("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        app.run("select.rect", json!({ "x": x, "y": y, "width": width, "height": height })).unwrap();
        app.run("edit.fill", json!({ "contents": contents })).unwrap();
        app.run("select.deselect", json!({})).unwrap();
        photocraft_doc::LayerId(layer)
    }

    /// Where the active layer's pixels are, as `[x, y, width, height]`.
    fn active_box(app: &PhotocraftApp) -> [i32; 4] {
        let state = app.session.active().unwrap();
        let layer = state.doc.layer(state.active_layer.unwrap()).unwrap();
        let b = photocraft_compose::layer_bounds(layer, state.doc.bounds());
        [b.x0, b.y0, b.width() as i32, b.height() as i32]
    }

    #[test]
    fn a_capture_of_the_selection_is_the_selected_area_or_the_selected_layers_alone() {
        let mut app = app();
        // The selected layer alone, cropped to its pixels: neither the Background under it nor
        // the layer over it is in the picture.
        let layer = filled_layer(&mut app, "black", [4, 6, 20, 10]);
        let alone = tool(&mut app, "capture-view", json!({ "mode": "selection" })).unwrap();
        assert_eq!((alone["mode"].clone(), alone["region"].clone(), alone["scale"].clone()), (json!("selection"), json!([4, 6, 20, 10]), json!(1.0)));
        assert_eq!((alone["width"].clone(), alone["height"].clone()), (json!(20), json!(10)));
        assert!(alone.get("viewState").is_none());
        filled_layer(&mut app, "white", [0, 0, 64, 32]);
        photocraft_engine::layer_multi_cmds::set_selection(&mut app.session, vec![layer], Some(layer), Some(layer)).unwrap();
        let under = tool(&mut app, "capture-view", json!({ "mode": "selection" })).unwrap();
        assert_eq!(under["region"], json!([4, 6, 20, 10]));
        assert_eq!(under["image"], alone["image"], "the white layer over it is not drawn");
        // A pixel selection is an area of the picture as it shows.
        app.run("select.rect", json!({ "x": 2, "y": 2, "width": 10, "height": 5 })).unwrap();
        let area = tool(&mut app, "capture-view", json!({ "mode": "selection" })).unwrap();
        assert_eq!((area["region"].clone(), area["width"].clone(), area["height"].clone()), (json!([2, 2, 10, 5]), json!(10), json!(5)));
        let whole = tool(&mut app, "capture-view", json!({ "mode": "whole" })).unwrap();
        assert!(whole.get("region").is_none(), "the other modes answer as before");
        // A selected layer with nothing on it is nothing selected, which Studio reads by its code.
        app.run("select.deselect", json!({})).unwrap();
        app.run("layer.new.layer", json!({})).unwrap();
        assert!(tool(&mut app, "capture-view", json!({ "mode": "selection" })).unwrap_err().starts_with("NOTHING_SELECTED: "));
        assert!(tool(&mut app, "capture-view", json!({ "mode": "sideways" })).unwrap_err().contains("`current`, `whole` or `selection`"));
    }

    #[test]
    fn a_picture_with_a_placement_goes_back_where_it_was_captured() {
        let mut app = app();
        app.run("select.rect", json!({ "x": 2, "y": 2, "width": 10, "height": 5 })).unwrap();
        let shot = tool(&mut app, "capture-view", json!({ "mode": "selection" })).unwrap();
        app.run("select.deselect", json!({})).unwrap();
        let bundle = |placement: Option<Value>| {
            let mut mesh =
                json!({ "id": "mesh_render_image", "material": { "textureDataUrl": format!("data:image/png;base64,{}", shot["image"].as_str().unwrap()) } });
            if let Some(placement) = placement {
                mesh["placement"] = placement;
            }
            json!({ "bundle": { "meshes": [mesh] } })
        };
        let before = layer_count(&mut app);
        tool(&mut app, "import-mesh-bundle", bundle(Some(json!({ "region": shot["region"] })))).unwrap();
        assert_eq!(layer_count(&mut app), before + 1);
        assert_eq!(active_box(&app), [2, 2, 10, 5], "over the region it was captured from");
        // One undo step, as any import.
        tool(&mut app, "undo", json!({})).unwrap();
        assert_eq!(layer_count(&mut app), before);
        // A larger region of the same proportions is covered too.
        tool(&mut app, "import-mesh-bundle", bundle(Some(json!({ "region": [4, 4, 20, 10] })))).unwrap();
        assert_eq!(active_box(&app), [4, 4, 20, 10]);
        // Without a placement the picture lands as Place puts it: its own size, on the canvas's centre.
        tool(&mut app, "import-mesh-bundle", bundle(None)).unwrap();
        let own = active_box(&app);
        assert_eq!((own[2], own[3]), (10, 5));
        assert!((own[0] - 27).abs() <= 1 && (own[1] - 14).abs() <= 1, "{own:?}");
        // A placement that is not a region places nothing.
        let before = layer_count(&mut app);
        for bad in [json!([1, 2, 3]), json!([0, 0, 0, 10]), json!([0, 0, 10, -1]), json!([0, 0, "10", 10]), json!([0, 0, 10, 10, 10]), json!("here")] {
            let error = tool(&mut app, "import-mesh-bundle", bundle(Some(json!({ "region": bad })))).unwrap_err();
            assert!(error.starts_with("INVALID_PLACEMENT: "), "{bad}: {error}");
        }
        assert_eq!(layer_count(&mut app), before);
    }
}
