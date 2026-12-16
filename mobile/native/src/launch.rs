//! The link a cold start was opened with. tao takes `maris://` links that
//! reach a running app (`RunEvent::Opened`), but on a cold start the link
//! comes only in the options UIKit passes when the first scene connects, and
//! tao drops those. Its app delegate's
//! `application:configurationForConnectingSceneSession:options:` sees them
//! first, so `catch` wraps that method, keeps the first URL and calls tao's
//! own. tao defines the class when the event loop is made, so `catch` must
//! run after `Builder::build` and before `App::run`.

use std::{
    ffi::{c_char, c_void, CStr},
    sync::Mutex,
};

type Id = *mut c_void;
type Sel = *const c_void;
type Configure = extern "C" fn(Id, Sel, Id, Id, Id) -> Id;

extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn class_getInstanceMethod(class: Id, selector: Sel) -> Id;
    fn method_setImplementation(method: Id, implementation: *const c_void) -> *const c_void;
    fn objc_msgSend();
}

/// tao's method, called after the link is kept.
static ORIGINAL: Mutex<Option<Configure>> = Mutex::new(None);
static LINK: Mutex<Option<String>> = Mutex::new(None);

/// Wraps tao's method once. Does nothing if tao no longer defines it.
pub fn catch() {
    unsafe {
        let class = objc_getClass(c"AppDelegate".as_ptr());
        if class.is_null() {
            return;
        }
        let selector = sel_registerName(c"application:configurationForConnectingSceneSession:options:".as_ptr());
        let method = class_getInstanceMethod(class, selector);
        if method.is_null() {
            return;
        }
        let mut original = ORIGINAL.lock().expect("not poisoned");
        if original.is_none() {
            let previous = method_setImplementation(method, configure as *const c_void);
            *original = Some(std::mem::transmute::<*const c_void, Configure>(previous));
        }
    }
}

/// The link the app was started with, once.
pub fn take() -> Option<String> {
    LINK.lock().expect("not poisoned").take()
}

extern "C" fn configure(this: Id, selector: Sel, application: Id, session: Id, options: Id) -> Id {
    if let Some(url) = unsafe { first_url(options) } {
        *LINK.lock().expect("not poisoned") = Some(url);
    }
    let original = ORIGINAL.lock().expect("not poisoned").expect("set before it is called");
    original(this, selector, application, session, options)
}

/// `options.URLContexts.anyObject.URL.absoluteString`, if there is one.
unsafe fn first_url(options: Id) -> Option<String> {
    let send: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const c_void);
    let mut object = options;
    for name in [c"URLContexts", c"anyObject", c"URL", c"absoluteString"] {
        if object.is_null() {
            return None;
        }
        object = send(object, sel_registerName(name.as_ptr()));
    }
    if object.is_null() {
        return None;
    }
    let text: extern "C" fn(Id, Sel) -> *const c_char = std::mem::transmute(objc_msgSend as *const c_void);
    let bytes = text(object, sel_registerName(c"UTF8String".as_ptr()));
    (!bytes.is_null()).then(|| CStr::from_ptr(bytes).to_string_lossy().into_owned())
}
