//! ERD 탭의 그림 — resin 뷰어(@jhzlo/resin)를 창 안의 WKWebView 로 띄운다. resin 을 올리는 일이 판 올리기 하나로 끝나게
//! 그리기, 찾기, 초점, 패널, 보기는 모두 웹 쪽(gpui/web/erd/page.js, 묶음은 scripts/build-erd-web.mjs)이 한다.
//! 여기는 웹뷰를 GPUI 창의 NSView 아래에 붙이고 자리를 맞추고, 원문을 넘기고, 웹이 보낸 말(window.webkit.messageHandlers.amber)을
//! 받는 길만 갖는다. 네트워크는 쓰지 않는다 — 페이지, 스크립트, CSS 를 실행 파일에 구워 loadHTMLString 으로 연다.

use std::ffi::CString;
use std::sync::Mutex;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{ClassType, define_class, msg_send};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const SCRIPT: &str = include_str!("../vendor/resin-viewer/erd.js");
const STYLE: &str = include_str!("../vendor/resin-viewer/erd.css");

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct CgPoint {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct CgSize {
    w: f64,
    h: f64,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct CgRect {
    origin: CgPoint,
    size: CgSize,
}
unsafe impl Encode for CgPoint {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}
unsafe impl Encode for CgSize {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}
unsafe impl Encode for CgRect {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[CgPoint::ENCODING, CgSize::ENCODING]);
}

/// 웹이 보낸 말이 가는 곳 — 웹뷰는 창마다 하나라 하나면 된다
static SINK: Mutex<Option<UnboundedSender<String>>> = Mutex::new(None);

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "AmberErdBridge"]
    struct Bridge;

    impl Bridge {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive(&self, _ucc: *mut AnyObject, message: *mut AnyObject) {
            let body: *mut AnyObject = unsafe { msg_send![message, body] };
            if let Some(text) = ns_string(body)
                && let Some(tx) = SINK.lock().unwrap().as_ref()
            {
                let _ = tx.unbounded_send(text);
            }
        }
    }
);

fn ns_string(obj: *mut AnyObject) -> Option<String> {
    let cls = AnyClass::get(c"NSString")?;
    if obj.is_null() {
        return None;
    }
    let is: Bool = unsafe { msg_send![obj, isKindOfClass: cls] };
    if !is.as_bool() {
        return None;
    }
    let p: *const std::ffi::c_char = unsafe { msg_send![obj, UTF8String] };
    (!p.is_null()).then(|| {
        unsafe { std::ffi::CStr::from_ptr(p) }
            .to_string_lossy()
            .into_owned()
    })
}

fn to_ns(s: &str) -> *mut AnyObject {
    let cls = AnyClass::get(c"NSString").unwrap();
    // NUL 은 웹에 넘길 일이 없다(JSON 은 \u0000 으로 쓴다)
    let c = CString::new(s.replace('\0', "")).unwrap();
    unsafe { msg_send![cls, stringWithUTF8String: c.as_ptr()] }
}

pub struct ErdWeb {
    web: Retained<AnyObject>,
    _bridge: Retained<Bridge>,
    ready: bool,
    /// 페이지가 뜨기 전에 부른 것 — 'ready' 를 받으면 차례로 보낸다
    pending: Vec<String>,
    frame: Option<CgRect>,
    hidden: bool,
}

impl ErdWeb {
    /// 창의 NSView 아래에 웹뷰를 붙인다. 받는 쪽은 웹이 보낸 JSON 문자열을 받는다
    pub fn attach(window: &gpui_kit::Window) -> Option<(Self, UnboundedReceiver<String>)> {
        let RawWindowHandle::AppKit(h) = HasWindowHandle::window_handle(window).ok()?.as_raw()
        else {
            return None;
        };
        let parent = h.ns_view.as_ptr().cast::<AnyObject>();
        let (tx, rx) = unbounded();
        *SINK.lock().unwrap() = Some(tx);
        unsafe {
            let bridge: Retained<Bridge> = msg_send![Bridge::class(), new];
            let cfg: *mut AnyObject = msg_send![AnyClass::get(c"WKWebViewConfiguration")?, new];
            let ucc: *mut AnyObject = msg_send![cfg, userContentController];
            let _: () = msg_send![ucc, addScriptMessageHandler: &*bridge, name: to_ns("amber")];
            let zero = CgRect {
                origin: CgPoint { x: 0., y: 0. },
                size: CgSize { w: 0., h: 0. },
            };
            let alloc: *mut AnyObject = msg_send![AnyClass::get(c"WKWebView")?, alloc];
            let web: *mut AnyObject = msg_send![alloc, initWithFrame: zero, configuration: cfg];
            let web = Retained::from_raw(web);
            let _: () = msg_send![cfg, release];
            let web = web?;
            // 판은 페이지가 칠한다 — 뜨는 사이 흰 판이 번쩍이지 않게
            let no: *mut AnyObject = msg_send![AnyClass::get(c"NSNumber")?, numberWithBool: false];
            let _: () = msg_send![&*web, setValue: no, forKey: to_ns("drawsBackground")];
            let _: () = msg_send![&*web, setHidden: true];
            let _: () = msg_send![parent, addSubview: &*web];
            let html = format!(
                "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{STYLE}</style></head>\
                 <body><script>{SCRIPT}</script></body></html>"
            );
            let _: *mut AnyObject = msg_send![&*web, loadHTMLString: to_ns(&html), baseURL: std::ptr::null_mut::<AnyObject>()];
            Some((
                Self {
                    web,
                    _bridge: bridge,
                    ready: false,
                    pending: Vec::new(),
                    frame: None,
                    hidden: true,
                },
                rx,
            ))
        }
    }

    /// 페이지가 'ready' 를 보냈다 — 처음 설정(init)을 먼저, 그다음 기다리던 것을 차례로
    pub fn on_ready(&mut self, init: String) {
        self.ready = true;
        self.eval_now(&init);
        for js in std::mem::take(&mut self.pending) {
            self.eval_now(&js);
        }
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// 키보드를 웹뷰로(⌘F 로 찾기 바를 열 때)
    pub fn focus(&self) {
        unsafe {
            let win: *mut AnyObject = msg_send![&*self.web, window];
            if !win.is_null() {
                let _: Bool = msg_send![win, makeFirstResponder: &*self.web];
            }
        }
    }

    /// 키보드를 GPUI 로 되돌린다 — 웹뷰를 누르면 AppKit 이 웹뷰를 first responder 로 삼고, GPUI 는 스스로 되찾지
    /// 않는다. 웹뷰를 그대로 숨기면 창이 first responder 가 되어 앱 전체 입력이 죽는다
    pub fn release_focus(&self) {
        unsafe {
            let win: *mut AnyObject = msg_send![&*self.web, window];
            if win.is_null() {
                return;
            }
            let fr: *mut AnyObject = msg_send![win, firstResponder];
            let Some(ns_view) = AnyClass::get(c"NSView") else {
                return;
            };
            let lost = if fr == win {
                true
            } else if fr.is_null() {
                false
            } else {
                let is_view: Bool = msg_send![fr, isKindOfClass: ns_view];
                is_view.as_bool() && {
                    let inside: Bool = msg_send![fr, isDescendantOf: &*self.web];
                    inside.as_bool()
                }
            };
            if lost {
                let parent: *mut AnyObject = msg_send![&*self.web, superview];
                if !parent.is_null() {
                    let _: Bool = msg_send![win, makeFirstResponder: parent];
                }
            }
        }
    }

    pub fn eval(&mut self, js: String) {
        if self.ready {
            self.eval_now(&js);
        } else {
            self.pending.push(js);
        }
    }

    fn eval_now(&self, js: &str) {
        unsafe {
            let _: () = msg_send![&*self.web, evaluateJavaScript: to_ns(js), completionHandler: std::ptr::null_mut::<AnyObject>()];
        }
    }

    /// 창 안의 자리(왼쪽 위 기준, 논리 픽셀)에 맞춘다
    pub fn place(&mut self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            let parent: *mut AnyObject = msg_send![&*self.web, superview];
            if parent.is_null() {
                return;
            }
            let flipped: Bool = msg_send![parent, isFlipped];
            let bounds: CgRect = msg_send![parent, bounds];
            let top = if flipped.as_bool() {
                y as f64
            } else {
                bounds.size.h - (y + h) as f64
            };
            let rect = CgRect {
                origin: CgPoint {
                    x: x as f64,
                    y: top,
                },
                size: CgSize {
                    w: w as f64,
                    h: h as f64,
                },
            };
            if self.frame != Some(rect) {
                self.frame = Some(rect);
                let _: () = msg_send![&*self.web, setFrame: rect];
            }
        }
        self.set_hidden(false);
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        if self.hidden != hidden {
            if hidden {
                self.release_focus();
            }
            self.hidden = hidden;
            unsafe {
                let _: () = msg_send![&*self.web, setHidden: hidden];
            }
        }
    }

    pub fn hidden(&self) -> bool {
        self.hidden
    }
}

impl Drop for ErdWeb {
    fn drop(&mut self) {
        unsafe {
            let _: () = msg_send![&*self.web, removeFromSuperview];
        }
    }
}
