//! The original of a message (`wavelope_core::original`: the page made of its HTML part, which
//! runs nothing and calls home only if it may) in a window of its own, for when what the sheet
//! shows (our subset of it: `rich.rs`) isn't enough: a `WKWebView` filling the window, as a gpui
//! `NativeView` (composited under gpui's own content, where its element is). JavaScript is off in
//! it, too. A click on a link opens it in the browser (`Navigation`); the page itself never goes
//! anywhere. The window closes once the message's original wouldn't open as it is there: its sender
//! blocked, say (`sheet::original_stays`).

use std::ptr::NonNull;

use anyhow::{Context as _, Result};
use gpui::{
    App, AppContext, Context, FocusHandle, Focusable, NativeView, Render, SharedString,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSError, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationType, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};

use wavelope_core::original::{allows, inline_attachments, inline_images, page};

use crate::LogErr;
use crate::debug_log;
use crate::keys::CloseWindow;
use crate::mail::{self, MailEvent};
use crate::sheet;
use crate::store::{Email, EmailId, RemoteContent, StoreContext as _};
use crate::theme::theme;

/// The window's size when it opens: about as wide as mail is laid out for.
const SIZE: (f32, f32) = (820., 900.);

/// Opens the original of `email` (its HTML part) in a window of its own. Nothing happens for a
/// message with no HTML part.
pub fn open(email: &Email, cx: &mut App) {
    if crate::off_screen() {
        debug_log(format_args!(
            "would open the original of email {}",
            email.id
        ));
        return;
    }
    // Its inline images first, from the server if they aren't here (in the background).
    let store = cx.store();
    if store.remote_content(email) == RemoteContent::Allowed {
        let wanted = inline_attachments(store, email.id);
        if wanted
            .iter()
            .any(|attachment| store.downloaded(attachment).is_none())
        {
            let email = email.clone();
            crate::downloads::fetch_all(wanted, cx, move |cx| show(&email, cx));
            return;
        }
    }
    show(email, cx);
}

fn show(email: &Email, cx: &mut App) {
    let store = cx.store();
    // Its sender may have been blocked as its images came.
    if !sheet::original_stays(store, email.id, RemoteContent::Blocked) {
        return;
    }
    let html = store.html(email.id).log_err("read the original");
    let Some(html) = html.flatten() else {
        return;
    };
    let remote = store.remote_content(email);
    let images = match remote {
        RemoteContent::Allowed => inline_images(store, email.id),
        RemoteContent::Blocked => Vec::new(),
    };
    let page = page(&html, remote, &images);
    let id = email.id;
    let title: SharedString = email.subject.clone().into();
    let bounds = gpui::Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx);
    let result = cx.open_window(
        crate::place_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(title),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_min_size: Some(size(px(360.), px(300.))),
            ..Default::default()
        }),
        |window, cx| cx.new(|cx| OriginalWindow::new(id, &page, remote, window, cx)),
    );
    if result.log_err("open the original").is_some() {
        log::info!(
            "opened the original of email {id} (remote content {})",
            match remote {
                RemoteContent::Allowed => "allowed",
                RemoteContent::Blocked => "blocked",
            }
        );
    }
}

pub struct OriginalWindow {
    id: EmailId,
    focus_handle: FocusHandle,
    /// The web view, in the window: gpui keeps it there while this is kept.
    view: Option<NativeView>,
    /// Kept for as long as the window: the web view's delegate (which it holds weakly).
    _navigation: Option<Retained<Navigation>>,
    _mail: Subscription,
}

impl OriginalWindow {
    fn new(
        id: EmailId,
        page: &str,
        loaded: RemoteContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let (view, navigation) = web_view(id, page, window, cx)
            .log_err(format_args!("show the original of email {id}"))
            .unzip();
        // The web view has the keyboard (arrows and space scroll it), but ⌘W is the window's.
        match &view {
            Some(view) => {
                view.reserve_action::<CloseWindow>();
                window.focus(&view.focus_handle(cx), cx);
            }
            None => window.focus(&focus_handle, cx),
        }
        let _mail = cx.subscribe_in(&mail::mail(cx), window, move |_, _, event, window, cx| {
            if matches!(event, MailEvent::Changed) && !sheet::original_stays(cx.store(), id, loaded)
            {
                log::info!("closed the original of email {id}: it wouldn't open now");
                window.remove_window();
            }
        });
        Self {
            id,
            focus_handle,
            view,
            _navigation: navigation,
            _mail,
        }
    }

    fn close(&mut self, _: &CloseWindow, window: &mut Window, _: &mut Context<Self>) {
        log::debug!("closed the original of email {}", self.id);
        window.remove_window();
    }
}

/// A web view loading `page`, attached to `window` (the element `NativeView` makes shows it).
fn web_view(
    id: EmailId,
    page: &str,
    window: &mut Window,
    cx: &mut App,
) -> Result<(NativeView, Retained<Navigation>)> {
    let mtm = MainThreadMarker::new().context("not on the main thread")?;
    // SAFETY: WebKit's own calls, on the main thread (`mtm`), each given what it takes. The
    // delegate, which the web view holds weakly, is returned to be kept for as long as it is.
    let (web_view, navigation) = unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        configuration
            .defaultWebpagePreferences()
            .setAllowsContentJavaScript(false);
        let frame = NSRect::new(
            NSPoint::new(0., 0.),
            NSSize::new(SIZE.0.into(), SIZE.1.into()),
        );
        let web_view =
            WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &configuration);
        let navigation = Navigation::new(id, mtm);
        // A link pressed hard would load its page here, to preview it.
        web_view.setAllowsLinkPreview(false);
        web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*navigation)));
        web_view.loadHTMLString_baseURL(&NSString::from_str(page), None);
        (web_view, navigation)
    };
    let pointer = NonNull::from(&*web_view).cast();
    // SAFETY: a live NSView in no view hierarchy; gpui retains it, and decides its frame.
    let view = unsafe { NativeView::new(pointer, window, cx) }?;
    Ok((view, navigation))
}

impl Focusable for OriginalWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OriginalWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Original")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close))
            .size_full()
            .bg(theme(cx).sheet)
            .children(self.view.clone())
    }
}

define_class!(
    /// The web view's navigation delegate: the page loads what it was given, and a link
    /// clicked opens in the browser instead (`allows`).
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WavelopeOriginalNavigation"]
    #[ivars = i64]
    struct Navigation;

    // SAFETY: an `NSObject`, which has all the protocol asks for.
    unsafe impl NSObjectProtocol for Navigation {}

    // SAFETY: its methods take what WebKit's header says they do.
    unsafe impl WKNavigationDelegate for Navigation {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: the action WebKit is asking about, alive for this call.
            let (url, link) = unsafe {
                let url = action.request().URL().and_then(|url| url.absoluteString());
                let link = action.navigationType() == WKNavigationType::LinkActivated;
                (url.map(|url| url.to_string()).unwrap_or_default(), link)
            };
            let policy = match allows(&url, link) {
                Some(true) => WKNavigationActionPolicy::Allow,
                Some(false) => {
                    debug_log(format_args!("opened link {url}"));
                    crate::opening::url(&url).log_err("open a link");
                    WKNavigationActionPolicy::Cancel
                }
                None => WKNavigationActionPolicy::Cancel,
            };
            decision_handler.call((policy,));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            log::debug!("loaded the original of email {}", self.ivars());
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(
            &self,
            _web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            log::warn!("the original's web view failed to load: {error:?}");
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(
            &self,
            _web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            log::warn!("the original's web view failed: {error:?}");
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn content_process_terminated(&self, _web_view: &WKWebView) {
            log::warn!("the original's web view: its content process ended");
        }
    }
);

impl Navigation {
    /// For the original of email `id`.
    fn new(id: EmailId, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(id.0);
        // SAFETY: `NSObject`'s `init`, for an object just allocated with its ivars set.
        unsafe { msg_send![super(this), init] }
    }
}
