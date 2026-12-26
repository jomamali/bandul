use sycamore::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::HtmlScriptElement;

#[wasm_bindgen]
extern "C" {
    // Exposed globally once mq_js_bundle.js finishes loading
    #[wasm_bindgen(js_name = load)]
    fn mq_load(wasm_path: &str);
}

fn boot_macroquad(wasm_url: &'static str) {
    let window = web_sys::window().expect("no window");
    let document = window.document().expect("no document");

    // Avoid injecting the script twice on re-renders
    if document.get_element_by_id("mq-bundle").is_some() {
        mq_load(wasm_url);
        return;
    }

    let script: HtmlScriptElement = document
        .create_element("script")
        .unwrap()
        .dyn_into()
        .unwrap();
    script.set_id("mq-bundle");
    script.set_src("mq_js_bundle.js");

    let onload = Closure::<dyn FnMut()>::new(move || {
        mq_load(wasm_url);
    });
    script.set_onload(Some(onload.as_ref().unchecked_ref()));
    onload.forget();

    document.body().unwrap().append_child(&script).unwrap();
}

#[component]
fn App() -> View {
    let started = create_signal(false);

    on_mount(move || {
        // #glcanvas is now in the DOM; boot Macroquad into it
        boot_macroquad("experiment.wasm");
        started.set(true);
    });

    view! {
        div(class = "shell") {
            header {
                h2 { "Comfy-Style Macroquad in Sycamore" }
                p {
                    (if started.get() { "Canvas active — click canvas to focus controls (WASD + Space)" } else { "Loading WASM..." })
                }
            }
            // Macroquad's JS glue looks up this exact canvas ID
            canvas(id = "glcanvas", tabindex = "1") {}
        }
    }
}

fn main() {
    let document = web_sys::window().unwrap().document().unwrap();
    let root = document.get_element_by_id("app").unwrap();
    sycamore::render_to(|| view! { App {} }, &root);
}
