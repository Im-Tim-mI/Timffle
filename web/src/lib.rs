#![deny(clippy::unwrap_used)]

//! Ruffle web frontend.
mod audio;
mod builder;
mod external_interface;
mod fps;
mod input;
mod log_adapter;
mod navigator;
mod storage;
mod ui;
mod zip;

use crate::builder::RuffleInstanceBuilder;

// Timffle: count allocated bytes for `System.totalMemory`/`freeMemory`.
#[global_allocator]
static GLOBAL: ruffle_core::memory::CountingAllocator<std::alloc::System> =
    ruffle_core::memory::CountingAllocator(std::alloc::System);
use external_interface::{external_to_js_value, js_to_external_value};
use input::{
    key_descriptor_from_parts, web_input_to_ruffle_key_descriptor, web_to_ruffle_text_control,
};
use js_sys::{Error as JsError, Uint8Array};
use ruffle_core::context::UpdateContext;
use ruffle_core::context_menu::ContextMenuCallback;
use ruffle_core::events::{
    GamepadButton, ImeCursorArea, ImeEvent, ImeNotification, ImePurpose, MouseButton,
    MouseWheelDelta, PlayerNotification, TextControlCode,
};
use ruffle_core::swf::{Rectangle, Twips};
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::{FloatDuration, Player, PlayerEvent, StaticCallstack, ViewportDimensions};
use ruffle_web_common::JsResult;
use serde::Serialize;
use slotmap::{SlotMap, new_key_type};
use std::any::Any;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::{
    cell::{Cell, RefCell},
    error::Error,
    num::NonZeroI32,
};
use tracing_subscriber::layer::{Layered, SubscriberExt};
use tracing_subscriber::registry::Registry;
use tracing_wasm::{WASMLayer, WASMLayerConfigBuilder};
use ui::WebUiBackend;
use url::Url;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::prelude::*;
use web_sys::{
    AddEventListenerOptions, ClipboardEvent, Element, EventTarget, FocusEvent,
    Gamepad as WebGamepad, GamepadButton as WebGamepadButton, HtmlCanvasElement, HtmlElement,
    KeyboardEvent, Node, PageTransitionEvent, PointerEvent, ShadowRoot, WebGlContextEvent,
    WheelEvent, Window,
};

static RUFFLE_GLOBAL_PANIC: Once = Once::new();

new_key_type! {
    /// An opaque handle to a `RuffleInstance` inside the pool.
    ///
    /// This type is exported to JS, and is used to interact with the library.
    #[wasm_bindgen]
    pub struct RuffleHandle;
}

thread_local! {
    /// We store the actual instances of the ruffle core in a static pool.
    /// This gives us a clear boundary between the JS side and Rust side, avoiding
    /// issues with lifetimes and type parameters (which cannot be exported with wasm-bindgen).
    static INSTANCES: RefCell<SlotMap<RuffleHandle, RefCell<RuffleInstance>>> = RefCell::new(SlotMap::with_key());

    static CURRENT_CONTEXT: RefCell<Option<*mut UpdateContext<'static>>> = const { RefCell::new(None) };
}

type AnimationHandler = Closure<dyn FnMut(f64)>;

struct JsCallback<E> {
    target: EventTarget,
    name: &'static str,
    is_capture: bool,
    closure: Closure<dyn FnMut(E)>,
}

impl<E: FromWasmAbi + 'static> JsCallback<E> {
    pub fn register<T: AsRef<EventTarget>, C: FnMut(E) + 'static>(
        target: &T,
        name: &'static str,
        is_capture: bool,
        closure: C,
    ) -> Self {
        let target = target.as_ref();
        let closure = Closure::new(closure);

        let options = AddEventListenerOptions::new();
        options.set_passive(false);
        options.set_capture(is_capture);
        target
            .add_event_listener_with_callback_and_add_event_listener_options(
                name,
                closure.as_ref().unchecked_ref(),
                &options,
            )
            .warn_on_error();

        Self {
            target: target.clone(),
            name,
            is_capture,
            closure,
        }
    }
}

impl<E> Drop for JsCallback<E> {
    fn drop(&mut self) {
        self.target
            .remove_event_listener_with_callback_and_bool(
                self.name,
                self.closure.as_ref().unchecked_ref(),
                self.is_capture,
            )
            .warn_on_error()
    }
}

struct RuffleInstance {
    core: Arc<Mutex<Player>>,
    callstack: Option<StaticCallstack>,
    js_player: JavascriptPlayer,
    canvas: HtmlCanvasElement,
    canvas_width: i32,
    canvas_height: i32,
    device_pixel_ratio: f64,
    window: Window,
    timestamp: Option<f64>,
    animation_handler: Option<AnimationHandler>, // requestAnimationFrame callback
    animation_handler_id: Option<NonZeroI32>,    // requestAnimationFrame id
    background_tick_mode: bool,
    /// Timffle: a frame was not drawn in background tick mode; draw it once the page is shown.
    render_pending: bool,
    /// Timffle: the page listens for `framerendered`; only then is the JS
    /// player told about each drawn frame (see `set_frame_events`).
    frame_events: bool,
    mouse_move_callback: Option<JsCallback<PointerEvent>>,
    mouse_enter_callback: Option<JsCallback<PointerEvent>>,
    mouse_leave_callback: Option<JsCallback<PointerEvent>>,
    mouse_down_callback: Option<JsCallback<PointerEvent>>,
    mouse_up_callback: Option<JsCallback<PointerEvent>>,
    mouse_wheel_callback: Option<JsCallback<WheelEvent>>,
    key_down_callback: Option<JsCallback<KeyboardEvent>>,
    key_up_callback: Option<JsCallback<KeyboardEvent>>,
    paste_callback: Option<JsCallback<ClipboardEvent>>,
    pageshow_callback: Option<JsCallback<PageTransitionEvent>>,
    pagehide_callback: Option<JsCallback<PageTransitionEvent>>,
    focusin_callback: Option<JsCallback<FocusEvent>>,
    focusout_callback: Option<JsCallback<FocusEvent>>,
    focus_on_press_callback: Option<JsCallback<PointerEvent>>,
    webglcontextlost_callback: Option<JsCallback<WebGlContextEvent>>,
    has_focus: bool,
    trace_observer: Rc<RefCell<JsValue>>,
    log_subscriber: Arc<Layered<WASMLayer, Registry>>,
    pressed_buttons: Vec<GamepadButton>,
    /// Timffle: IME notifications from the core (see `tick`).
    notification_receiver: async_channel::Receiver<PlayerNotification>,
    /// Timffle: frame-rate statistics for the fps overlay.
    fps: fps::FrameStats,
    /// Timffle: wheel notches vs. smooth scrolling (see `ruffle_core::wheel`).
    wheel: RefCell<ruffle_core::wheel::WheelAccumulator>,
    /// Timffle: where input injected through `inject_input` last put the
    /// mouse, in viewport (device) pixels.
    injected_mouse: Cell<(f64, f64)>,
}

#[wasm_bindgen(raw_module = "./internal/player/inner.js")]
unsafe extern "C" {
    #[derive(Clone)]
    pub type JavascriptPlayer;

    #[wasm_bindgen(method, js_name = "onCallbackAvailable")]
    fn on_callback_available(this: &JavascriptPlayer, name: &str);

    #[wasm_bindgen(method, js_name = "getObjectId")]
    fn get_object_id(this: &JavascriptPlayer) -> Option<String>;

    #[wasm_bindgen(method, catch, js_name = "callFSCommand")]
    fn call_fs_command(this: &JavascriptPlayer, command: &str, args: &str)
    -> Result<bool, JsValue>;

    #[wasm_bindgen(method)]
    fn panic(this: &JavascriptPlayer, error: &JsError);

    #[wasm_bindgen(method, js_name = "displayRootMovieDownloadFailedMessage")]
    fn display_root_movie_download_failed_message(
        this: &JavascriptPlayer,
        invalid_swf: bool,
        fetch_error: String,
    );

    #[wasm_bindgen(method, js_name = "displayRestoredFromBfcacheMessage")]
    fn display_restored_from_bfcache_message(this: &JavascriptPlayer);

    #[wasm_bindgen(method, js_name = "displayMessage")]
    fn display_message(this: &JavascriptPlayer, message: &str);

    #[wasm_bindgen(method, getter, js_name = "isFullscreen")]
    fn is_fullscreen(this: &JavascriptPlayer) -> bool;

    #[wasm_bindgen(catch, method, js_name = "setFullscreen")]
    fn set_fullscreen(this: &JavascriptPlayer, is_full: bool) -> Result<(), JsValue>;

    // Timffle: `Stage.mouseLock` (Pointer Lock API); returns whether the
    // request was made.
    #[wasm_bindgen(method, js_name = "setMouseLock")]
    fn set_mouse_lock(this: &JavascriptPlayer, lock: bool) -> bool;

    #[wasm_bindgen(method, js_name = "setMetadata")]
    fn set_metadata(this: &JavascriptPlayer, metadata: JsValue);

    #[wasm_bindgen(method, js_name = "openVirtualKeyboard")]
    fn open_virtual_keyboard(this: &JavascriptPlayer);

    #[wasm_bindgen(method, js_name = "closeVirtualKeyboard")]
    fn close_virtual_keyboard(this: &JavascriptPlayer);

    #[wasm_bindgen(method, js_name = "isVirtualKeyboardFocused")]
    fn is_virtual_keyboard_focused(this: &JavascriptPlayer) -> bool;

    // Timffle: input method (IME) support. Coordinates are CSS pixels
    // relative to the player's canvas.
    #[wasm_bindgen(method, js_name = "imeReady")]
    fn ime_ready(this: &JavascriptPlayer, password: bool, x: f64, y: f64, width: f64, height: f64);

    #[wasm_bindgen(method, js_name = "imeNotReady")]
    fn ime_not_ready(this: &JavascriptPlayer);

    // Timffle: the core drew a new frame onto the canvas; the size is the
    // viewport in device pixels.
    #[wasm_bindgen(method, js_name = "onFrameRendered")]
    fn on_frame_rendered(this: &JavascriptPlayer, width: u32, height: u32);

    #[wasm_bindgen(method, js_name = "imeSetPurpose")]
    fn ime_set_purpose(this: &JavascriptPlayer, password: bool);

    #[wasm_bindgen(method, js_name = "imeSetCursorArea")]
    fn ime_set_cursor_area(this: &JavascriptPlayer, x: f64, y: f64, width: f64, height: f64);

    #[wasm_bindgen(method, js_name = "displayUnsupportedVideo")]
    fn display_unsupported_video(this: &JavascriptPlayer, url: &str);

    #[wasm_bindgen(method, js_name = "displayClipboardModal")]
    fn display_clipboard_modal(this: &JavascriptPlayer, access_denied: bool);

    #[wasm_bindgen(method, js_name = "suppressContextMenu")]
    fn suppress_context_menu(this: &JavascriptPlayer);

    #[wasm_bindgen(method, js_name = "reloadWithCanvasRenderer")]
    fn reload_with_canvas_renderer(this: &JavascriptPlayer);
}

#[derive(Debug, Clone)]
pub struct SocketProxy {
    host: String,
    port: u16,

    proxy_url: String,
}

/// Metadata about the playing SWF file to be passed back to JavaScript.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MovieMetadata {
    width: f64,
    height: f64,
    frame_rate: f32,
    num_frames: u16,
    swf_version: u8,
    background_color: Option<String>,
    is_action_script_3: bool,
    #[serde(rename = "uncompressedLength")]
    uncompressed_len: i32,
}

#[derive(Debug, Clone, Copy)]
pub enum ScrollingBehavior {
    Always,
    Never,
    Smart,
}

#[derive(Debug, Clone, Copy)]
pub enum DeviceFontRenderer {
    Embedded,
    Canvas,
}

#[wasm_bindgen]
impl RuffleHandle {
    /// Stream an arbitrary movie file from (presumably) the Internet.
    ///
    /// This method should only be called once per player.
    ///
    /// `parameters` are *extra* parameters to set on the LoaderInfo -
    /// parameters from `movie_url` query parameters will be automatically added.
    pub fn stream_from(&self, movie_url: String, parameters: JsValue) -> Result<(), JsValue> {
        let _ = self.with_core_mut(|core| {
            let parameters_to_load = parse_movie_parameters(&parameters);

            let ruffle = *self;
            let on_metadata = move |swf_header: &ruffle_core::swf::HeaderExt| {
                ruffle.on_metadata(swf_header);
            };

            core.fetch_root_movie(movie_url, parameters_to_load, Box::new(on_metadata));
        });
        Ok(())
    }

    /// Play an arbitrary movie on this instance.
    ///
    /// This method should only be called once per player.
    pub fn load_data(
        &self,
        swf_data: Uint8Array,
        parameters: JsValue,
        swf_name: String,
    ) -> Result<(), JsValue> {
        let window = web_sys::window().ok_or("Expected window")?;
        let mut url = Url::from_str(&window.location().href()?)
            .map_err(|e| format!("Error creating url: {e}"))?;
        url.set_query(None);
        url.set_fragment(None);
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.pop();
            segments.push(&swf_name);
        }

        let mut movie = SwfMovieData::from_data(&swf_data.to_vec(), url.to_string(), None, None)
            .map_err(|e| {
                let _ = self.with_core_mut(|core| {
                    core.ui_mut()
                        .display_root_movie_download_failed_message(true, e.to_string());
                });
                format!("Error loading movie: {e}")
            })?;
        movie.append_parameters(parse_movie_parameters(&parameters));

        self.on_metadata(movie.header());

        let _ = self.with_core_mut(move |core| {
            core.update(|uc| {
                uc.set_root_movie(movie);
            });
        });

        Ok(())
    }

    pub fn play(&self) {
        let _ = self.with_core_mut(|core| {
            core.set_is_playing(true);
        });
    }

    pub fn pause(&self) {
        let _ = self.with_core_mut(|core| {
            core.set_is_playing(false);
        });
    }

    pub fn is_playing(&self) -> bool {
        self.with_core(|core| core.is_playing()).unwrap_or_default()
    }

    /// Timffle: turns the input-method (IME) composition path on or off.
    ///
    /// The web player turns it on for every platform; when off, keys reach
    /// the player exactly like in upstream Ruffle.
    pub fn set_ime_composition(&self, enabled: bool) {
        IME_COMPOSITION.store(enabled, Ordering::Relaxed);
    }

    /// Timffle: the browser's input method changed the text being composed
    /// or moved the caret inside it. `cursor` and `cursor_end` are UTF-8 byte
    /// offsets into `text` (the caret, or the selected part of the
    /// composition); `None` hides the caret. An empty `text` cancels the
    /// composition.
    pub fn ime_preedit(&self, text: String, cursor: Option<usize>, cursor_end: Option<usize>) {
        let _ = self.with_core_mut(|core| {
            core.handle_event(PlayerEvent::Ime(ImeEvent::Preedit(
                text,
                cursor.map(|c| (c, cursor_end.unwrap_or(c))),
            )));
        });
    }

    /// Timffle: the browser's input method committed `text` (`compositionend`).
    pub fn ime_commit(&self, text: String) {
        let _ = self.with_core_mut(|core| {
            // Like winit, clear the preedit first: `Commit` alone leaves the
            // composed text (and its IME range) in the field, so the committed
            // text would be typed twice and the next composition would overwrite
            // the previous character. An empty `text` (Escape) just cancels.
            core.handle_event(PlayerEvent::Ime(ImeEvent::Preedit(String::new(), None)));
            if !text.is_empty() {
                core.handle_event(PlayerEvent::Ime(ImeEvent::Commit(text)));
            }
        });
    }

    /// Switches to background tick mode, pausing the normal animation loop.
    /// Use `tick_for_background` to advance the player while the tab is hidden.
    pub fn enable_background_tick_mode(&self) {
        let _ = self.with_instance_mut(|instance| {
            if let Some(id) = instance.animation_handler_id.take() {
                let _ = instance.window.cancel_animation_frame(id.into());
            }
            instance.background_tick_mode = true;
            // Timffle: no custom cursor animation timer while the tab is hidden.
            let _ = instance.with_core_mut(|core| {
                if let Some(ui) = <dyn Any>::downcast_mut::<WebUiBackend>(core.ui_mut()) {
                    ui.set_background_tick_mode(true);
                }
            });
        });
    }

    /// Leaves background tick mode and reschedules the normal animation loop.
    /// Does not tick the core itself.
    pub fn restart_animation_loop(&self) {
        let _ = self.with_instance_mut(|instance| {
            instance.background_tick_mode = false;
            let _ = instance.with_core_mut(|core| {
                if let Some(ui) = <dyn Any>::downcast_mut::<WebUiBackend>(core.ui_mut()) {
                    ui.set_background_tick_mode(false);
                }
            });
            if let Some(handler) = &instance.animation_handler {
                let id = instance
                    .window
                    .request_animation_frame(handler.as_ref().unchecked_ref())
                    .unwrap_or_default();
                instance.animation_handler_id = NonZeroI32::new(id);
            }
        });
    }

    /// Ticks the game core once. Intended to be called from a Web Worker loop
    /// after calling `enable_background_tick_mode`.
    pub fn tick_for_background(&self, timestamp: f64) {
        self.tick(timestamp);
    }

    /// Timffle: draws the newest frame onto the canvas now, outside the
    /// animation loop — also in background tick mode, where the ticks run the
    /// movie without drawing. A page that captures or encodes the picture
    /// calls this and takes the canvas right after. Returns whether a frame
    /// was drawn (false when nothing changed since the last drawing).
    pub fn render_frame(&self) -> bool {
        let mut drawn = false;
        let mut frame_event = None;
        let _ = self.with_instance_mut(|instance| {
            let pending = instance.render_pending;
            let js_player = instance.frame_events.then(|| instance.js_player.clone());
            let _ = instance.with_core_mut(|core| {
                if core.needs_render() || pending {
                    core.render();
                    drawn = true;
                    if let Some(js_player) = js_player {
                        let dims = core.viewport_dimensions();
                        frame_event = Some((js_player, dims.width, dims.height));
                    }
                }
            });
            if drawn {
                instance.render_pending = false;
            }
        });
        // Timffle: the page's `framerendered` listeners run after the core and
        // the instance are released, so they may call back into the player.
        if let Some((js_player, width, height)) = frame_event {
            js_player.on_frame_rendered(width, height);
        }
        drawn
    }

    /// Timffle: whether the page wants a `framerendered` event for each drawn
    /// frame. Off until the page registers a listener, so a player nobody
    /// listens to does not build and dispatch an event every frame.
    pub fn set_frame_events(&self, enabled: bool) {
        let _ = self.with_instance_mut(|instance| {
            instance.frame_events = enabled;
        });
    }

    pub fn has_focus(&self) -> bool {
        self.with_instance(|instance| instance.has_focus)
            .unwrap_or_default()
    }

    pub fn volume(&self) -> f32 {
        self.with_core(|core| core.volume()).unwrap_or_default()
    }

    pub fn set_volume(&self, value: f32) {
        let _ = self.with_core_mut(|core| core.set_volume(value));
    }

    pub fn renderer_debug_info(&self) -> JsValue {
        self.with_core(|core| JsValue::from_str(&core.renderer().debug_info()))
            .unwrap_or(JsValue::NULL)
    }

    /// Timffle: the numbers for the fps overlay (JSON; see `fps::FrameStats::stats_json`).
    pub fn frame_stats(&self) -> JsValue {
        let source_fps = self.with_core(|core| core.frame_rate()).unwrap_or(0.0);
        self.with_instance(|instance| JsValue::from_str(&instance.fps.stats_json(source_fps)))
            .unwrap_or(JsValue::NULL)
    }

    pub fn renderer_name(&self) -> JsValue {
        self.with_core(|core| JsValue::from_str(core.renderer().name()))
            .unwrap_or(JsValue::NULL)
    }

    // after the context menu is closed, remember to call `clear_custom_menu_items`!
    pub fn prepare_context_menu(&self) -> JsValue {
        self.with_core_mut(|core| {
            let info = core.prepare_context_menu();
            serde_wasm_bindgen::to_value(&info).unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    }

    pub async fn run_context_menu_callback(&self, index: usize) {
        let is_paste = self
            .with_core_mut(|core| {
                let is_paste = core.mutate_with_update_context(|context| {
                    matches!(
                        context
                            .current_context_menu
                            .as_ref()
                            .map(|menu| menu.callback(index)),
                        Some(ContextMenuCallback::TextControl {
                            code: TextControlCode::Paste,
                            ..
                        })
                    )
                });
                if !is_paste {
                    core.run_context_menu_callback(index)
                }
                is_paste
            })
            .unwrap_or_default();

        // When the user selects paste, we need to use the Clipboard API which
        // requests the clipboard asynchronously, so that the browser can ask for permission.
        if is_paste {
            self.run_context_menu_callback_paste(index).await;
        }
    }

    async fn run_context_menu_callback_paste(&self, index: usize) {
        let window = web_sys::window().expect("Missing window");
        let navigator = window.navigator();
        // The Clipboard API is unavailable on e.g. non-secure pages.
        if !JsValue::from_str("clipboard").js_in(&navigator) {
            tracing::warn!("Clipboard unsupported");
            let _ = self.with_instance(|inst| inst.js_player.display_clipboard_modal(false));
            return;
        }
        let clipboard = window.navigator().clipboard();

        let promise = clipboard.read_text();
        tracing::debug!("Requested text from clipboard");
        let clipboard = wasm_bindgen_futures::JsFuture::from(promise)
            .await
            .ok()
            .and_then(|value| value.as_string());
        let Some(clipboard) = clipboard else {
            tracing::warn!("Clipboard permission denied");
            let _ = self.with_instance(|inst| inst.js_player.display_clipboard_modal(true));
            return;
        };

        if !clipboard.is_empty() {
            let _ = self.with_core_mut(|core| {
                core.mutate_with_update_context(|context| {
                    <dyn Any>::downcast_mut::<WebUiBackend>(context.ui)
                        .expect("Web UI backend")
                        .set_clipboard_content_buffer(clipboard);
                });
                core.run_context_menu_callback(index);
            });
        } else {
            tracing::info!("Clipboard was empty");
        }
    }

    pub fn set_fullscreen(&self, is_fullscreen: bool) {
        let _ = self.with_core_mut(|core| core.set_fullscreen(is_fullscreen));
    }

    /// Timffle: the page reports that the pointer lock changed (the user
    /// pressed Escape, or the browser granted/refused the request).
    pub fn set_mouse_lock(&self, locked: bool) {
        let _ = self.with_core_mut(|core| core.set_mouse_lock(locked));
    }

    pub fn clear_custom_menu_items(&self) {
        let _ = self.with_core_mut(Player::clear_custom_menu_items);
    }

    pub fn destroy(&self) {
        // Remove instance from the active list.
        let _ = self.remove_instance();
        // Instance is dropped at this point.
    }

    /// Timffle: throws in JavaScript when the ActionScript callback threw and
    /// `ExternalInterface.marshallExceptions` is true.
    pub fn call_exposed_callback(
        &self,
        name: &str,
        #[expect(clippy::boxed_local)] // for js_bind
        args: Box<[JsValue]>,
    ) -> Result<JsValue, JsValue> {
        let args = args.iter().map(js_to_external_value);
        let throw = |message: String| JsValue::from(js_sys::Error::new(&message));

        // Re-entrant callbacks need to return through the hole that was punched through for them
        // We record the context of external functions, and then if we get an internal callback
        // during the same call we'll reuse that.
        // This is unsafe by nature. I don't know any safe way to do this.
        if let Some(context) = CURRENT_CONTEXT.with(|v| *v.borrow()) {
            unsafe {
                if let Some(callback) = (*context).external_interface.get_callback(name) {
                    return callback
                        .call_checked(&mut *context, name, args)
                        .map(external_to_js_value)
                        .map_err(throw);
                }
            }
        }

        match self.with_core_mut(|core| core.call_internal_interface_checked(name, args)) {
            Ok(Ok(value)) => Ok(external_to_js_value(value)),
            Ok(Err(message)) => Err(throw(message)),
            Err(_) => Ok(JsValue::UNDEFINED),
        }
    }

    pub fn set_trace_observer(&self, observer: JsValue) {
        let _ = self.with_instance(|instance| {
            *instance.trace_observer.borrow_mut() = observer;
        });
    }

    /// Returns the web AudioContext used by this player.
    /// Returns `None` if the audio backend does not use Web Audio.
    pub fn audio_context(&self) -> Option<web_sys::AudioContext> {
        self.with_core_mut(|core| {
            <dyn Any>::downcast_ref::<audio::WebAudioBackend>(core.audio())
                .map(|audio| audio.audio_context().clone())
        })
        .unwrap_or_default()
    }

    /// Timffle: the Web Audio node every sound of this player passes through
    /// (already connected to the destination). `None` without Web Audio.
    pub fn audio_output_node(&self) -> Option<web_sys::AudioNode> {
        self.with_core_mut(|core| {
            <dyn Any>::downcast_ref::<audio::WebAudioBackend>(core.audio())
                .map(|audio| audio.audio_output().clone().into())
        })
        .unwrap_or_default()
    }

    /// Timffle: feeds input from the page (a virtual pad, a controller app)
    /// into the movie as if it came from the keyboard and mouse. `message` is
    /// an object with an `ev` array; each event has `k`:
    /// - `key` `{code, key?, down}`: `code` as in `KeyboardEvent.code`,
    ///   `key` as in `KeyboardEvent.key` (derived from `code` when missing);
    /// - `text` `{text}`: typed text (an input method's result);
    /// - `at` `{x, y}`: the mouse moves to this fraction of the viewport;
    /// - `button` `{button: "left"|"middle"|"right", down}`: at the last `at`;
    /// - `wheel` `{dy}`: lines, positive scrolls down.
    /// Other kinds are ignored. Returns whether any event was applied.
    pub fn inject_input(&self, message: JsValue) -> bool {
        // Timffle: the property names cross into JavaScript once per thread,
        // not once per field per event (a controller app sends a stream of
        // `at` events).
        thread_local! {
            static NAMES: [(&'static str, JsValue); 10] = [
                "ev", "k", "down", "code", "key", "text", "x", "y", "button", "dy",
            ]
            .map(|name| (name, JsValue::from_str(name)));
        }
        let get = |object: &JsValue, name: &str| {
            NAMES.with(|names| {
                let key = names
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, key)| key.clone())
                    .unwrap_or_else(|| JsValue::from_str(name));
                js_sys::Reflect::get(object, &key).unwrap_or(JsValue::UNDEFINED)
            })
        };
        let events = get(&message, "ev");
        let Some(events) = events.dyn_ref::<js_sys::Array>() else {
            return false;
        };
        let mut taken = false;
        let _ = self.with_instance(|instance| {
            let _ = instance.with_core_mut(|core| {
                let dims = core.viewport_dimensions();
                for event in events.iter() {
                    let kind = get(&event, "k").as_string().unwrap_or_default();
                    let down = get(&event, "down").as_bool().unwrap_or(false);
                    match kind.as_str() {
                        "key" => {
                            let code = get(&event, "code").as_string().unwrap_or_default();
                            if code.is_empty() {
                                continue;
                            }
                            let key_name = get(&event, "key")
                                .as_string()
                                .unwrap_or_else(|| key_name_from_code(&code));
                            // Timffle: mapped straight from the strings (a
                            // `KeyboardEventInit` without a location is
                            // location 0, as before).
                            let key = key_descriptor_from_parts(&code, &key_name, 0);
                            if down {
                                core.handle_event(PlayerEvent::KeyDown { key });
                                if let Some(control_code) =
                                    web_to_ruffle_text_control(&key_name, &code, false, false)
                                {
                                    if control_code != TextControlCode::Paste {
                                        core.handle_event(PlayerEvent::TextControl {
                                            code: control_code,
                                        });
                                    }
                                } else if let Some(codepoint) = key.logical_key.character() {
                                    core.handle_event(PlayerEvent::TextInput { codepoint });
                                }
                            } else {
                                core.handle_event(PlayerEvent::KeyUp { key });
                            }
                            taken = true;
                        }
                        "text" => {
                            for codepoint in
                                get(&event, "text").as_string().unwrap_or_default().chars()
                            {
                                core.handle_event(PlayerEvent::TextInput { codepoint });
                                taken = true;
                            }
                        }
                        "at" => {
                            let fraction = |name: &str| {
                                get(&event, name).as_f64().unwrap_or(0.0).clamp(0.0, 1.0)
                            };
                            let x = fraction("x") * f64::from(dims.width);
                            let y = fraction("y") * f64::from(dims.height);
                            instance.injected_mouse.set((x, y));
                            core.handle_event(PlayerEvent::MouseMove { x, y });
                            taken = true;
                        }
                        "button" => {
                            let (x, y) = instance.injected_mouse.get();
                            let button = match get(&event, "button").as_string().as_deref() {
                                Some("right") => MouseButton::Right,
                                Some("middle") => MouseButton::Middle,
                                _ => MouseButton::Left,
                            };
                            if down {
                                core.handle_event(PlayerEvent::MouseDown {
                                    x,
                                    y,
                                    button,
                                    index: None,
                                });
                            } else {
                                core.handle_event(PlayerEvent::MouseUp { x, y, button });
                            }
                            taken = true;
                        }
                        "wheel" => {
                            let dy = get(&event, "dy").as_f64().unwrap_or(0.0);
                            if dy != 0.0 && dy.is_finite() {
                                core.handle_event(PlayerEvent::MouseWheel {
                                    delta: MouseWheelDelta::Lines(-dy),
                                });
                                taken = true;
                            }
                        }
                        _ => {}
                    }
                }
            });
        });
        taken
    }

    /// Returns whether the `simd128` target feature was enabled at build time.
    /// This is intended to discriminate between the two WebAssembly module
    /// versions, one of which uses WebAssembly extensions, and the other one
    /// being "vanilla". `simd128` is used as proxy for most extensions, since
    /// no other WebAssembly target feature is exposed to `cfg!`.
    pub fn is_wasm_simd_used() -> bool {
        cfg!(target_feature = "simd128")
    }
}

impl RuffleHandle {
    async fn new_internal(
        parent: HtmlElement,
        js_player: JavascriptPlayer,
        config: RuffleInstanceBuilder,
    ) -> Result<Self, Box<dyn Error>> {
        let log_subscriber = config.create_log_subscriber();
        let _subscriber = tracing::subscriber::set_default(log_subscriber.clone());
        let window = web_sys::window().ok_or("Expected window")?;

        let player = config
            .create_player(js_player.clone(), log_subscriber.clone())
            .await?;

        parent
            .append_child(&player.canvas.clone().into())
            .into_js_result()?;

        let mut callstack = None;
        if let Ok(core) = player.core.try_lock() {
            callstack = Some(core.callstack());
        }

        // Create instance.
        let instance = RuffleInstance {
            core: player.core,
            callstack,
            js_player: js_player.clone(),
            canvas: player.canvas.clone(),
            canvas_width: 0, // Initialize canvas width and height to 0 to force an initial canvas resize.
            canvas_height: 0,
            device_pixel_ratio: window.device_pixel_ratio(),
            window: window.clone(),
            animation_handler: None,
            animation_handler_id: None,
            background_tick_mode: false,
            render_pending: false,
            frame_events: false,
            fps: fps::FrameStats::new(),
            wheel: RefCell::new(ruffle_core::wheel::WheelAccumulator::new()),
            injected_mouse: Cell::new((0.0, 0.0)),
            mouse_move_callback: None,
            mouse_enter_callback: None,
            mouse_leave_callback: None,
            mouse_down_callback: None,
            mouse_up_callback: None,
            mouse_wheel_callback: None,
            key_down_callback: None,
            key_up_callback: None,
            paste_callback: None,
            pageshow_callback: None,
            pagehide_callback: None,
            focusin_callback: None,
            focusout_callback: None,
            focus_on_press_callback: None,
            webglcontextlost_callback: None,
            timestamp: None,
            has_focus: false,
            trace_observer: player.trace_observer,
            log_subscriber,
            pressed_buttons: vec![],
            notification_receiver: player.notification_receiver,
        };

        // Prevent touch-scrolling on canvas.
        player
            .canvas
            .style()
            .set_property("touch-action", "none")
            .warn_on_error();

        // Register the instance and create the animation frame closure.
        let ruffle = Self::add_instance(instance)?;

        // For backward compatibility.
        parent.set_tab_index(-1);

        let shadow_host = Self::get_shadow_host(&parent);
        Self::set_up_focus_management(ruffle, shadow_host.unwrap_or(parent))?;

        // Create the animation frame closure.
        ruffle.with_instance_mut(|instance| {
            instance.animation_handler = Some(Closure::new(move |timestamp| {
                ruffle.tick(timestamp);
            }));

            // Create mouse move handler.
            instance.mouse_move_callback = Some(JsCallback::register(
                &player.canvas,
                "pointermove",
                false,
                move |js_event: PointerEvent| {
                    let _ = ruffle.with_instance(move |instance| {
                        let dpr = instance.device_pixel_ratio;
                        let _ = instance.with_core_mut(|core| {
                            // Timffle: under Pointer Lock (`Stage.mouseLock`) the
                            // position is frozen and only `movementX/Y` change; Flash
                            // reports that motion in screen pixels, the browser in
                            // CSS pixels.
                            if core.mouse_lock() {
                                core.handle_event(PlayerEvent::MouseMoveRelative {
                                    dx: f64::from(js_event.movement_x()) * dpr,
                                    dy: f64::from(js_event.movement_y()) * dpr,
                                });
                                return;
                            }
                            // Timffle: the browser delivers one `pointermove` per
                            // animation frame and folds the pointer samples it got
                            // in between into `getCoalescedEvents()`. Flash Player
                            // gets every sample from the system, and a movie sees
                            // each as a `mouseMove`: a drawing app draws through
                            // them, and an object carried with the mouse is
                            // hit-tested where it was drawn last (see
                            // `Player::drag_pick_uses_previous_position`), so the
                            // samples between two frames decide whether the pointer
                            // reaches what is below it. Replay them all, in order,
                            // placed relative to the delivered event (their own
                            // `offsetX/Y` are not reliable in every browser).
                            // `getCoalescedEvents` exists only in secure contexts
                            // (https, localhost); on a plain http game site the
                            // event has no such method, and calling it would throw
                            // inside the core lock and stop the player for good.
                            let base_x = js_event.offset_x();
                            let base_y = js_event.offset_y();
                            let client_x = f64::from(js_event.client_x());
                            let client_y = f64::from(js_event.client_y());
                            let mut replayed = false;
                            // Whether the method exists is a property of the
                            // page (secure context or not), so it is looked up
                            // once, not per pointer event.
                            thread_local! {
                                static HAS_COALESCED: Cell<Option<bool>> = const { Cell::new(None) };
                            }
                            let has_coalesced = HAS_COALESCED.with(|cell| {
                                cell.get().unwrap_or_else(|| {
                                    let has = js_sys::Reflect::get(
                                        &js_event,
                                        &JsValue::from_str("getCoalescedEvents"),
                                    )
                                    .ok()
                                    .is_some_and(|f| f.is_function());
                                    cell.set(Some(has));
                                    has
                                })
                            });
                            let samples = if has_coalesced {
                                js_event.get_coalesced_events()
                            } else {
                                js_sys::Array::new()
                            };
                            for sample in samples.iter() {
                                let Some(sample) = sample.dyn_ref::<PointerEvent>() else {
                                    continue;
                                };
                                let x = base_x + (f64::from(sample.client_x()) - client_x);
                                let y = base_y + (f64::from(sample.client_y()) - client_y);
                                core.handle_event(PlayerEvent::MouseMove {
                                    x: x * dpr,
                                    y: y * dpr,
                                });
                                replayed = true;
                            }
                            if !replayed {
                                core.handle_event(PlayerEvent::MouseMove {
                                    x: base_x * dpr,
                                    y: base_y * dpr,
                                });
                            }
                        });
                        if instance.has_focus {
                            js_event.prevent_default();
                        }
                    });
                },
            ));

            // Create mouse enter handler.
            instance.mouse_enter_callback = Some(JsCallback::register(
                &player.canvas,
                "pointerenter",
                false,
                move |_js_event: PointerEvent| {
                    let _ = ruffle.with_instance(move |instance| {
                        let _ = instance.with_core_mut(|core| {
                            core.set_mouse_in_stage(true);
                        });
                    });
                },
            ));

            // Create mouse leave handler.
            instance.mouse_leave_callback = Some(JsCallback::register(
                &player.canvas,
                "pointerleave",
                false,
                move |_js_event: PointerEvent| {
                    let _ = ruffle.with_instance(move |instance| {
                        let _ = instance.with_core_mut(|core| {
                            core.set_mouse_in_stage(false);
                            core.handle_event(PlayerEvent::MouseLeave);
                        });
                    });
                },
            ));

            // Create mouse down handler.
            let js_player_callback = js_player.clone();
            instance.mouse_down_callback = Some(JsCallback::register(
                &player.canvas,
                "pointerdown",
                false,
                move |js_event: PointerEvent| {
                    let js_player_callback = js_player_callback.clone();
                    let _ = ruffle.with_instance(move |instance| {
                        if let Some(target) = js_event.current_target() {
                            let _ = target
                                .unchecked_ref::<Element>()
                                .set_pointer_capture(js_event.pointer_id());
                        }
                        let device_pixel_ratio = instance.device_pixel_ratio;
                        let button = match js_event.button() {
                            0 => MouseButton::Left,
                            1 => MouseButton::Middle,
                            2 => MouseButton::Right,
                            _ => MouseButton::Unknown,
                        };
                        let event = PlayerEvent::MouseDown {
                            x: js_event.offset_x() * device_pixel_ratio,
                            y: js_event.offset_y() * device_pixel_ratio,
                            button,
                            // TODO The index should be provided by the browser, not calculated.
                            index: None,
                        };
                        let handled = instance
                            .with_core_mut(|core| core.handle_event(event))
                            .unwrap_or_default();

                        if handled && matches!(button, MouseButton::Right) {
                            js_player_callback.suppress_context_menu();
                        }

                        js_event.prevent_default();
                    });
                },
            ));

            // Create mouse up handler.
            instance.mouse_up_callback = Some(JsCallback::register(
                &player.canvas,
                "pointerup",
                false,
                move |js_event: PointerEvent| {
                    let _ = ruffle.with_instance(|instance| {
                        if let Some(target) = js_event.current_target() {
                            let _ = target
                                .unchecked_ref::<Element>()
                                .release_pointer_capture(js_event.pointer_id());
                        }
                        let event = PlayerEvent::MouseUp {
                            x: js_event.offset_x() * instance.device_pixel_ratio,
                            y: js_event.offset_y() * instance.device_pixel_ratio,
                            button: match js_event.button() {
                                0 => MouseButton::Left,
                                1 => MouseButton::Middle,
                                2 => MouseButton::Right,
                                _ => MouseButton::Unknown,
                            },
                        };
                        let _ = instance.with_core_mut(|core| {
                            core.handle_event(event);
                        });

                        if instance.has_focus {
                            js_event.prevent_default();
                        }
                    });
                },
            ));

            // Create mouse wheel handler.
            instance.mouse_wheel_callback = Some(JsCallback::register(
                &player.canvas,
                "wheel",
                false,
                move |js_event: WheelEvent| {
                    let _ = ruffle.with_instance(|instance| {
                        // Timffle: wheel notches become 3 lines each like Flash;
                        // trackpad pixels add up to whole lines first (see
                        // `ruffle_core::wheel`). The wheel state is borrowed only
                        // briefly: the movie's handler may call back into the page.
                        use ruffle_core::wheel::WheelInput;
                        let time = js_event.time_stamp();
                        // `deltaMode` must be read before `deltaY`, or Firefox
                        // converts line deltas to pixels.
                        let mode = js_event.delta_mode();
                        let delta_y = js_event.delta_y();
                        let delta = {
                            let mut wheel = instance.wheel.borrow_mut();
                            let input = match mode {
                                WheelEvent::DOM_DELTA_LINE => WheelInput::Lines(-delta_y),
                                WheelEvent::DOM_DELTA_PIXEL => {
                                    let legacy = js_sys::Reflect::get(
                                        &js_event,
                                        &JsValue::from_str("wheelDeltaY"),
                                    )
                                    .ok()
                                    .and_then(|value| value.as_f64());
                                    wheel.classify_pixels(-delta_y, legacy, time)
                                }
                                WheelEvent::DOM_DELTA_PAGE => WheelInput::Notches(-delta_y),
                                _ => return,
                            };
                            wheel.push(input, time)
                        };
                        let _ = instance.with_core_mut(|core| {
                            let scroll_handled = match delta {
                                Some(delta) => {
                                    let handled =
                                        core.handle_event(PlayerEvent::MouseWheel { delta });
                                    instance.wheel.borrow_mut().set_handled(handled);
                                    handled
                                }
                                // Not a whole line yet: keep the page still if the
                                // movie took the gesture's previous event.
                                None => instance.wheel.borrow().gesture_handled(time),
                            };
                            match config.scrolling_behavior {
                                ScrollingBehavior::Always => {
                                    // Do not prevent scrolling
                                }
                                ScrollingBehavior::Never => {
                                    // Always prevent scrolling
                                    js_event.prevent_default();
                                }
                                ScrollingBehavior::Smart => {
                                    if scroll_handled {
                                        // AVM2 logic
                                        js_event.prevent_default();
                                    }
                                    if core.should_prevent_scrolling() {
                                        // AVM1 logic
                                        js_event.prevent_default();
                                    }
                                }
                            }
                        });
                    });
                },
            ));

            // Create keydown event handler.
            instance.key_down_callback = Some(JsCallback::register(
                &window,
                "keydown",
                false,
                move |js_event: KeyboardEvent| {
                    // Timffle: keys consumed by the input method (CJK composition)
                    // reach the player through the composition events on the
                    // hidden input element instead; forwarding them here typed the
                    // raw key (e.g. a lone Bopomofo symbol) and prevent_default()
                    // broke the composition.
                    if is_ime_key(&js_event) {
                        return;
                    }
                    let _ = ruffle.with_instance(|instance| {
                        if instance.has_focus {
                            let mut paste_event = false;
                            let _ = instance.with_core_mut(|core| {
                                let key = web_input_to_ruffle_key_descriptor(&js_event);
                                let is_ctrl_cmd = js_event.ctrl_key() || js_event.meta_key();
                                core.handle_event(PlayerEvent::KeyDown { key });

                                if let Some(control_code) = web_to_ruffle_text_control(
                                    &js_event.key(),
                                    &js_event.code(),
                                    is_ctrl_cmd,
                                    js_event.shift_key(),
                                ) {
                                    paste_event = control_code == TextControlCode::Paste;
                                    // The JS paste event fires separately and the clipboard text is not available until then,
                                    // so we need to wait before handling it
                                    if !paste_event {
                                        core.handle_event(PlayerEvent::TextControl {
                                            code: control_code,
                                        });
                                    }
                                } else if let Some(codepoint) = key.logical_key.character() {
                                    core.handle_event(PlayerEvent::TextInput { codepoint });
                                }
                            });

                            // Don't prevent the JS paste event from firing
                            if !paste_event {
                                js_event.prevent_default();
                            }
                        }
                    });
                },
            ));

            instance.paste_callback = Some(JsCallback::register(
                &window,
                "paste",
                false,
                move |js_event: ClipboardEvent| {
                    let _ = ruffle.with_instance(|instance| {
                        if instance.has_focus {
                            let _ = instance.with_core_mut(|core| {
                                let clipboard_content =
                                    if let Some(content) = js_event.clipboard_data() {
                                        content.get_data("text/plain").unwrap_or_default()
                                    } else {
                                        "".into()
                                    };
                                <dyn Any>::downcast_mut::<WebUiBackend>(core.ui_mut())
                                    .expect("Web UI backend")
                                    .set_clipboard_content_buffer(clipboard_content);
                                core.handle_event(PlayerEvent::TextControl {
                                    code: TextControlCode::Paste,
                                });
                            });
                            js_event.prevent_default();
                        }
                    });
                },
            ));

            // Create keyup event handler.
            instance.key_up_callback = Some(JsCallback::register(
                &window,
                "keyup",
                false,
                move |js_event: KeyboardEvent| {
                    if is_ime_key(&js_event) {
                        return;
                    }
                    let _ = ruffle.with_instance(|instance| {
                        if instance.has_focus {
                            let _ = instance.with_core_mut(|core| {
                                let key = web_input_to_ruffle_key_descriptor(&js_event);
                                core.handle_event(PlayerEvent::KeyUp { key });
                            });
                            js_event.prevent_default();
                        }
                    });
                },
            ));

            // Create webglcontextlost handler.
            let js_player_callback = js_player.clone();
            instance.webglcontextlost_callback = Some(JsCallback::register(
                &player.canvas,
                "webglcontextlost",
                false,
                move |_js_event: WebGlContextEvent| {
                    INSTANCES.with(|instances| {
                        if instances.borrow().len() >= 8 {
                            let _ = ruffle.remove_instance();
                            js_player_callback.reload_with_canvas_renderer();
                        }
                    });
                },
            ));

            // Create pageshow event handler.
            let js_player_callback = js_player.clone();
            instance.pageshow_callback = Some(JsCallback::register(
                &window,
                "pageshow",
                false,
                move |js_event: PageTransitionEvent| {
                    if js_event.persisted() {
                        js_player_callback.display_restored_from_bfcache_message();
                    }
                },
            ));

            // Create pagehide event handler.
            instance.pagehide_callback = Some(JsCallback::register(
                &window,
                "pagehide",
                false,
                move |_js_event: PageTransitionEvent| {
                    let _ = ruffle.with_core_mut(|core| {
                        core.flush_shared_objects();
                    });
                },
            ));
        })?;

        // Set initial timestamp and do initial tick to start animation loop.
        ruffle.tick(0.0);

        Ok(ruffle)
    }

    fn get_shadow_host(element: &HtmlElement) -> Option<HtmlElement> {
        element
            .get_root_node()
            .dyn_ref::<ShadowRoot>()
            .map(|root| root.host())
            .and_then(|el| el.dyn_into::<HtmlElement>().ok())
    }

    fn set_up_focus_management(
        ruffle: RuffleHandle,
        focus_target: HtmlElement,
    ) -> Result<(), RuffleInstanceError> {
        ruffle.with_instance_mut(|instance| {
            let focus_target_clone = focus_target.clone();
            instance.focusin_callback = Some(JsCallback::register(
                &focus_target,
                "focusin",
                false,
                move |js_event: FocusEvent| {
                    if let Some(related_target) = js_event.related_target() {
                        let related_target = related_target.dyn_ref::<Node>();
                        if focus_target_clone.contains(related_target) {
                            // Focus is changed within parent, we can ignore it.
                            return;
                        }
                    }

                    let _ = ruffle.with_instance_mut(|instance| {
                        if !instance.has_focus {
                            instance.has_focus = true;
                            let _ = instance.with_core_mut(|core| {
                                core.handle_event(PlayerEvent::FocusGained);
                            });
                        }
                    });
                },
            ));

            let focus_target_clone = focus_target.clone();
            instance.focusout_callback = Some(JsCallback::register(
                &focus_target,
                "focusout",
                false,
                move |js_event: FocusEvent| {
                    if let Some(related_target) = js_event.related_target() {
                        let related_target = related_target.dyn_ref::<Node>();
                        if focus_target_clone.contains(related_target) {
                            // Focus is changed within parent, we can ignore it.
                            return;
                        }
                    }

                    let _ = ruffle.with_instance_mut(|instance| {
                        if instance.has_focus {
                            let _ = instance.with_core_mut(|core| {
                                core.handle_event(PlayerEvent::FocusLost);
                            });
                            instance.has_focus = false;
                        }
                    });
                },
            ));

            let focus_target_clone = focus_target.clone();
            instance.focus_on_press_callback = Some(JsCallback::register(
                &focus_target,
                "pointerdown",
                // We want to set the focus as early as we can.
                true,
                move |_js_event| {
                    let has_focus = ruffle
                        .with_instance(|instance| instance.has_focus)
                        .unwrap_or_default();
                    if has_focus {
                        // We already have focus, no need to reset it.
                        return;
                    }

                    focus_target_clone.focus().warn_on_error();
                },
            ));
        })?;
        Ok(())
    }

    /// Registers a new Ruffle instance and returns the handle to the instance.
    fn add_instance(instance: RuffleInstance) -> Result<Self, RuffleInstanceError> {
        INSTANCES.try_with(|instances| {
            let mut instances = instances.try_borrow_mut()?;
            let ruffle = instances.insert(RefCell::new(instance));
            Ok(ruffle)
        })?
    }

    /// Unregisters a Ruffle instance, and returns the removed instance.
    fn remove_instance(self) -> Result<RuffleInstance, RuffleInstanceError> {
        INSTANCES.try_with(|instances| {
            let mut instances = instances.try_borrow_mut()?;
            if let Some(instance) = instances.remove(self) {
                Ok(instance.into_inner())
            } else {
                Err(RuffleInstanceError::InstanceNotFound)
            }
        })?
    }

    /// Runs the given function on this Ruffle instance.
    fn with_instance<F, O>(self, f: F) -> Result<O, RuffleInstanceError>
    where
        F: FnOnce(&RuffleInstance) -> O,
    {
        let ret = INSTANCES
            .try_with(|instances| {
                let instances = instances.try_borrow()?;
                if let Some(instance) = instances.get(self) {
                    let instance = instance.try_borrow()?;
                    let _subscriber =
                        tracing::subscriber::set_default(instance.log_subscriber.clone());
                    Ok(f(&instance))
                } else {
                    Err(RuffleInstanceError::InstanceNotFound)
                }
            })
            .map_err(RuffleInstanceError::from)
            .and_then(std::convert::identity);
        if let Err(e) = &ret {
            tracing::error!("{}", e);
        }
        ret
    }

    /// Runs the given function on this Ruffle instance.
    fn with_instance_mut<F, O>(self, f: F) -> Result<O, RuffleInstanceError>
    where
        F: FnOnce(&mut RuffleInstance) -> O,
    {
        let ret = INSTANCES
            .try_with(|instances| {
                let instances = instances.try_borrow()?;
                if let Some(instance) = instances.get(self) {
                    let mut instance = instance.try_borrow_mut()?;
                    let _subscriber =
                        tracing::subscriber::set_default(instance.log_subscriber.clone());
                    Ok(f(&mut instance))
                } else {
                    Err(RuffleInstanceError::InstanceNotFound)
                }
            })
            .map_err(RuffleInstanceError::from)
            .and_then(std::convert::identity);
        if let Err(e) = &ret {
            tracing::error!("{}", e);
        }
        ret
    }

    /// Runs the given function on this instance's `Player`.
    fn with_core<F, O>(self, f: F) -> Result<O, RuffleInstanceError>
    where
        F: FnOnce(&ruffle_core::Player) -> O,
    {
        let ret = INSTANCES
            .try_with(|instances| {
                let instances = instances.try_borrow()?;
                if let Some(instance) = instances.get(self) {
                    let instance = instance.try_borrow()?;
                    let _subscriber =
                        tracing::subscriber::set_default(instance.log_subscriber.clone());
                    // This clone lets us drop the instance borrow to avoid potential double-borrows.
                    let core = instance.core.clone();
                    drop(instance);
                    drop(instances);
                    let core = core
                        .try_lock()
                        .map_err(|_| RuffleInstanceError::TryLockError)?;
                    Ok(f(&core))
                } else {
                    Err(RuffleInstanceError::InstanceNotFound)
                }
            })
            .map_err(RuffleInstanceError::from)
            .and_then(std::convert::identity);
        if let Err(e) = &ret {
            tracing::error!("{}", e);
        }
        ret
    }

    /// Runs the given function on this instance's `Player`.
    fn with_core_mut<F, O>(self, f: F) -> Result<O, RuffleInstanceError>
    where
        F: FnOnce(&mut ruffle_core::Player) -> O,
    {
        let ret = INSTANCES
            .try_with(|instances| {
                let instances = instances.try_borrow()?;
                if let Some(instance) = instances.get(self) {
                    let instance = instance.try_borrow()?;
                    let _subscriber =
                        tracing::subscriber::set_default(instance.log_subscriber.clone());
                    // This clone lets us drop the instance to avoid potential double-borrows.
                    let core = instance.core.clone();
                    drop(instance);
                    drop(instances);
                    let mut core = core
                        .try_lock()
                        .map_err(|_| RuffleInstanceError::TryLockError)?;
                    Ok(f(&mut core))
                } else {
                    Err(RuffleInstanceError::InstanceNotFound)
                }
            })
            .map_err(RuffleInstanceError::from)
            .and_then(std::convert::identity);
        if let Err(e) = &ret {
            tracing::error!("{}", e);
        }
        ret
    }

    fn tick(self, timestamp: f64) {
        let mut dt = 0.0;
        let mut new_dimensions = None;
        let mut gamepad_button_events = Vec::new();
        let mut background = false;
        let mut render_pending = false;
        let mut ime_notifications = Vec::new();
        let mut ime_js_player = None;
        let mut frame_js_player = None;
        let mut frame_rendered = None;
        let _ = self.with_instance_mut(|instance| {
            background = instance.background_tick_mode;
            render_pending = instance.render_pending;
            if instance.frame_events {
                frame_js_player = Some(instance.js_player.clone());
            }

            // Timffle: collect IME notifications the core sent since the last tick.
            while let Ok(PlayerNotification::ImeNotification(notification)) =
                instance.notification_receiver.try_recv()
            {
                ime_notifications.push(notification);
            }
            if !ime_notifications.is_empty() && IME_COMPOSITION.load(Ordering::Relaxed) {
                ime_js_player = Some((instance.js_player.clone(), instance.device_pixel_ratio));
            }

            // Check for canvas resize.
            let canvas_width = instance.canvas.client_width();
            let canvas_height = instance.canvas.client_height();
            let device_pixel_ratio = instance.window.device_pixel_ratio(); // Changes via user zooming.
            if instance.canvas_width != canvas_width
                || instance.canvas_height != canvas_height
                || (instance.device_pixel_ratio - device_pixel_ratio).abs() >= f64::EPSILON
            {
                // If a canvas resizes, its drawing context will get scaled. You must reset
                // the width and height attributes of the canvas element to recreate the context.
                // (NOT the CSS width/height!)
                instance.canvas_width = canvas_width;
                instance.canvas_height = canvas_height;
                instance.device_pixel_ratio = device_pixel_ratio;

                // The actual viewport is scaled by DPI, bigger than CSS pixels.
                let viewport_width = (f64::from(canvas_width) * device_pixel_ratio) as u32;
                let viewport_height = (f64::from(canvas_height) * device_pixel_ratio) as u32;

                new_dimensions = Some((
                    instance.canvas.clone(),
                    viewport_width,
                    viewport_height,
                    device_pixel_ratio,
                ));
            }

            if let Ok(gamepads) = instance.window.navigator().get_gamepads()
                && let Some(gamepad) = gamepads.into_iter().next()
                && let Ok(gamepad) = gamepad.dyn_into::<WebGamepad>()
            {
                let mut pressed_buttons = Vec::new();

                let buttons = gamepad.buttons();
                for (index, button) in buttons.into_iter().enumerate() {
                    let Ok(button) = button.dyn_into::<WebGamepadButton>() else {
                        continue;
                    };

                    if !button.pressed() {
                        continue;
                    }

                    // See https://w3c.github.io/gamepad/#remapping
                    let gamepad_button = match index {
                        0 => GamepadButton::South,
                        1 => GamepadButton::East,
                        2 => GamepadButton::West,
                        3 => GamepadButton::North,
                        12 => GamepadButton::DPadUp,
                        13 => GamepadButton::DPadDown,
                        14 => GamepadButton::DPadLeft,
                        15 => GamepadButton::DPadRight,
                        _ => continue,
                    };

                    pressed_buttons.push(gamepad_button);
                }

                if pressed_buttons != instance.pressed_buttons {
                    for button in pressed_buttons.iter() {
                        if !instance.pressed_buttons.contains(button) {
                            gamepad_button_events
                                .push(PlayerEvent::GamepadButtonDown { button: *button });
                        }
                    }

                    for button in instance.pressed_buttons.iter() {
                        if !pressed_buttons.contains(button) {
                            gamepad_button_events
                                .push(PlayerEvent::GamepadButtonUp { button: *button });
                        }
                    }

                    instance.pressed_buttons = pressed_buttons;
                }
            }

            // Request next animation frame (skipped in background tick mode).
            if !instance.background_tick_mode {
                if let Some(handler) = &instance.animation_handler {
                    let id = instance
                        .window
                        .request_animation_frame(handler.as_ref().unchecked_ref())
                        .unwrap_or_default();
                    instance.animation_handler_id = NonZeroI32::new(id);
                } else {
                    instance.animation_handler_id = None;
                }
            }

            // Calculate the elapsed time since the last tick.
            dt = instance
                .timestamp
                .map_or(0.0, |prev_timestamp| timestamp - prev_timestamp);

            // Store the timestamp of the last tick.
            instance.timestamp = Some(timestamp);
        });

        // Tick the Ruffle core.
        // Timffle: the picture counter before and after the tick feeds the fps
        // overlay; it is read inside this one lock instead of two more
        // `with_core` round trips (slab lookup, borrow, Arc clone, subscriber
        // switch) per animation frame.
        let render_counts = self.with_core_mut(|core| {
            let renders_before = core.render_count();
            for event in gamepad_button_events {
                core.handle_event(event);
            }

            if let Some((ref canvas, viewport_width, viewport_height, device_pixel_ratio)) =
                new_dimensions
            {
                canvas.set_width(viewport_width);
                canvas.set_height(viewport_height);

                core.set_viewport_dimensions(ViewportDimensions {
                    width: viewport_width,
                    height: viewport_height,
                    scale_factor: device_pixel_ratio,
                });
            }

            core.tick(FloatDuration::from_millis(dt));

            // Timffle: forward IME state to the JS player (hidden input element).
            if let Some((js_player, device_pixel_ratio)) = ime_js_player {
                let view_matrix =
                    core.mutate_with_update_context(|context| context.stage.view_matrix());
                let to_css = |area: ImeCursorArea| -> (f64, f64, f64, f64) {
                    // Stage pixels -> viewport (device) pixels -> CSS pixels.
                    let rect = view_matrix
                        * Rectangle {
                            x_min: Twips::from_pixels(area.x),
                            y_min: Twips::from_pixels(area.y),
                            x_max: Twips::from_pixels(area.x + area.width),
                            y_max: Twips::from_pixels(area.y + area.height),
                        };
                    let scale = if device_pixel_ratio > 0.0 {
                        device_pixel_ratio
                    } else {
                        1.0
                    };
                    (
                        rect.x_min.to_pixels() / scale,
                        rect.y_min.to_pixels() / scale,
                        rect.width().to_pixels() / scale,
                        rect.height().to_pixels() / scale,
                    )
                };
                for notification in ime_notifications {
                    match notification {
                        ImeNotification::ImeReady {
                            purpose,
                            cursor_area,
                        } => {
                            let (x, y, w, h) = to_css(cursor_area);
                            js_player.ime_ready(
                                matches!(purpose, ImePurpose::Password),
                                x,
                                y,
                                w,
                                h,
                            );
                        }
                        ImeNotification::ImePurposeUpdated(purpose) => {
                            js_player.ime_set_purpose(matches!(purpose, ImePurpose::Password));
                        }
                        ImeNotification::ImeCursorAreaUpdated(cursor_area) => {
                            let (x, y, w, h) = to_css(cursor_area);
                            js_player.ime_set_cursor_area(x, y, w, h);
                        }
                        ImeNotification::ImeNotReady => js_player.ime_not_ready(),
                    }
                }
            }

            // Render if the core signals a new frame, or if we resized.
            let wants_render = core.needs_render() || new_dimensions.is_some() || render_pending;
            if background {
                // Timffle: nobody sees the canvas while the page is hidden, but the
                // background loop runs at the movie's frame rate, and drawing a big
                // stage every frame kept phones' GPUs busy long after the app was
                // left. The movie still gets its Event.RENDER every frame.
                core.dispatch_render_event();
                render_pending = wants_render;
            } else if wants_render {
                core.render();
                render_pending = false;
                // Timffle: remember the size for the page's `framerendered`
                // event; it is dispatched below, once the core is unlocked.
                if frame_js_player.is_some() {
                    let dims = core.viewport_dimensions();
                    frame_rendered = Some((dims.width, dims.height));
                }
            }
            (renders_before, core.render_count())
        });
        let _ = self.with_instance_mut(|instance| {
            instance.render_pending = render_pending;
            // Timffle: frame-rate statistics for the fps overlay. Both steps
            // run here, after the tick: `on_animation_frame` only depends on
            // the timestamps and the counter before the tick.
            if let Ok((renders_before, renders_total)) = render_counts {
                instance
                    .fps
                    .on_animation_frame(timestamp, dt, renders_before);
                instance
                    .fps
                    .after_frame(timestamp, background, renders_total);
            }
        });
        // Timffle: tell the page a new frame is on the canvas (a page that
        // encodes or captures the picture takes it now). Dispatched outside the
        // core lock so a listener may call `renderFrame()`, `injectInput()` or
        // read the frame stats without hitting "Unable to lock Ruffle core".
        if let (Some(js_player), Some((width, height))) = (&frame_js_player, frame_rendered) {
            js_player.on_frame_rendered(width, height);
        }
    }

    fn on_metadata(self, swf_header: &ruffle_core::swf::HeaderExt) {
        let _ = self.with_instance(|instance| {
            // Convert the background color to an HTML hex color ("#FFFFFF").
            let background_color = swf_header
                .background_color()
                .map(|color| format!("#{:06X}", color.to_rgb()));
            let metadata = MovieMetadata {
                width: swf_header.stage_size().width().to_pixels(),
                height: swf_header.stage_size().height().to_pixels(),
                frame_rate: swf_header.frame_rate().to_f32(),
                num_frames: swf_header.num_frames(),
                uncompressed_len: swf_header.uncompressed_len(),
                swf_version: swf_header.version(),
                background_color,
                is_action_script_3: swf_header.is_action_script_3(),
            };

            if let Ok(value) = serde_wasm_bindgen::to_value(&metadata) {
                instance.js_player.set_metadata(value);
            }
        });
    }
}

impl RuffleInstance {
    #[expect(dead_code)]
    fn with_core<F, O>(&self, f: F) -> Result<O, RuffleInstanceError>
    where
        F: FnOnce(&ruffle_core::Player) -> O,
    {
        let ret = self
            .core
            .try_lock()
            .map(|core| f(&core))
            .map_err(|_| RuffleInstanceError::TryLockError);
        if let Err(e) = &ret {
            tracing::error!("{}", e);
        }
        ret
    }

    fn with_core_mut<F, O>(&self, f: F) -> Result<O, RuffleInstanceError>
    where
        F: FnOnce(&mut ruffle_core::Player) -> O,
    {
        let ret = self
            .core
            .try_lock()
            .map(|mut core| f(&mut core))
            .map_err(|_| RuffleInstanceError::TryLockError);
        if let Err(e) = &ret {
            tracing::error!("{}", e);
        }
        ret
    }
}

impl Drop for RuffleInstance {
    fn drop(&mut self) {
        self.canvas.remove();

        // Stop all audio playing from the instance.
        let _ = self.with_core_mut(|core| {
            core.audio_mut().stop_all_sounds();
            core.flush_shared_objects();
        });

        // Cancel the animation handler, if it's still active.
        if let Some(id) = self.animation_handler_id {
            self.window
                .cancel_animation_frame(id.into())
                .warn_on_error();
        }
    }
}

#[derive(thiserror::Error, Debug)]
pub enum RuffleInstanceError {
    #[error("Unable to access INSTANCES threadlocal")]
    ThreadLocalAccessError(#[from] std::thread::AccessError),
    #[error("Unable to mutably borrow Ruffle instance")]
    CannotBorrow(#[from] std::cell::BorrowError),
    #[error("Unable to borrow Ruffle instance")]
    CannotBorrowMut(#[from] std::cell::BorrowMutError),
    #[error("Unable to lock Ruffle core")]
    TryLockError,
    #[error("Ruffle Instance ID does not exist")]
    InstanceNotFound,
}

/// Timffle: is this key event part of an input-method composition?
///
/// Chrome/Safari report IME-consumed keys with `keyCode` 229 (and `key`
/// "Process" on most platforms); the first key of a composition arrives
/// before `compositionstart`, so `isComposing` alone is not enough.
/// Timffle: `KeyboardEvent.key` for a `KeyboardEvent.code` when the sender
/// of injected input gave none (letters lower case, the digit row as digits,
/// Space as a space, everything else as its own name).
fn key_name_from_code(code: &str) -> String {
    match code {
        "Space" => " ".into(),
        _ if code.len() == 4 && code.starts_with("Key") => code[3..].to_ascii_lowercase(),
        _ if code.len() == 6 && code.starts_with("Digit") => code[5..].into(),
        _ => code.into(),
    }
}

fn is_ime_key(event: &KeyboardEvent) -> bool {
    // Timffle: `key()` builds a JavaScript string; test the two plain numbers
    // and booleans first so an ordinary key costs no allocation.
    IME_COMPOSITION.load(Ordering::Relaxed)
        && (event.key_code() == 229 || event.is_composing() || event.key() == "Process")
}

/// Timffle: whether the IME composition path is on (set by the web player, see
/// `RuffleHandle::set_ime_composition`).
static IME_COMPOSITION: AtomicBool = AtomicBool::new(false);

fn parse_movie_parameters(input: &JsValue) -> Vec<(String, String)> {
    let mut params = Vec::new();
    if let Ok(keys) = js_sys::Reflect::own_keys(input) {
        for key in keys.values().into_iter().flatten() {
            if let Ok(value) = js_sys::Reflect::get(input, &key)
                && let (Some(key), Some(value)) = (key.as_string(), value.as_string())
            {
                params.push((key, value))
            }
        }
    }
    params
}

#[wasm_bindgen(start)]
fn global_init() {
    // Redirect Log to Tracing
    let _ = tracing_log::LogTracer::builder()
        // wgpu crates are extremely verbose
        .ignore_crate("wgpu_hal")
        .ignore_crate("wgpu_core")
        .init();

    // This is the default, global log subscriber.
    // It should only catch things that aren't attached to a specific Ruffle instance,
    // as they have their own configurable loggers.
    let _ = tracing::subscriber::set_global_default(
        Registry::default().with(WASMLayer::new(
            WASMLayerConfigBuilder::new()
                .set_max_level(tracing::Level::INFO)
                .build(),
        )),
    );

    std::panic::set_hook(Box::new(|info| {
        RUFFLE_GLOBAL_PANIC.call_once(|| {
            console_error_panic_hook::hook(info);

            let _ = INSTANCES.try_with(|instances| {
                let mut players = Vec::new();

                // We have to be super cautious to not panic here, and not hold any borrows for
                // longer than we need to.
                // We grab all of the JsPlayers out from the list and release our hold, as they
                // may call back to destroy() - which will mutably borrow instances.

                if let Ok(instances) = instances.try_borrow() {
                    for (_, instance) in instances.iter() {
                        if let Ok((player, Some(callstack))) = instance
                            .try_borrow()
                            .map(|i| (i.js_player.clone(), i.callstack.clone()))
                        {
                            players.push((player, callstack));
                        }
                    }
                }
                for (player, callstack) in players {
                    let error = JsError::new(&info.to_string());
                    callstack.avm2(|callstack| {
                        let _ = js_sys::Reflect::set(
                            &error,
                            &"avmStack".into(),
                            &callstack.to_string().into(),
                        );
                    });
                    player.panic(&error);
                }
            });
        });
    }));

    tracing::info!("Ruffle WASM module has been initialized");
}
