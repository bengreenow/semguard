//! Changes under a directory, as macOS's `FSEvents` reports them.
//!
//! Linking `CoreServices` costs a process about 1.3 ms to start, loading `CoreFoundation`
//! and the runtime it brings, and semguard's server is the only part of semguard that watches.
//! So this crate loads both with `dlopen` when the first watch starts, and every other
//! `semguard` process starts without them.
#![cfg(target_os = "macos")]

use std::ffi::{CStr, OsStr, c_char, c_int, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr;
use std::sync::OnceLock;

/// What a watch saw.
#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    /// Something at or under this path changed.
    Changed(&'a Path),
    /// `FSEvents` dropped events: anything under the root may have changed.
    Lost,
}

/// A watch of a directory and everything under it, until dropped.
pub struct Watch {
    api: &'static Api,
    stream: *mut c_void,
    queue: *mut c_void,
}

// SAFETY: a watch is only its stream and its queue, which it touches only to start them
// and, when dropped, to stop and release them; FSEvents and libdispatch allow both from
// any thread.
unsafe impl Send for Watch {}

// SAFETY: a shared watch exposes nothing: no method reads its stream or its queue.
unsafe impl Sync for Watch {}

impl std::fmt::Debug for Watch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watch").finish_non_exhaustive()
    }
}

/// What the stream calls with each event: the closure a watch was made with.
type Listener = Box<dyn Fn(Event<'_>) + Send>;

impl Watch {
    /// Watches `root` and everything under it, calling `changed` with each event, one
    /// batch at a time, on a thread of the watch's own. Paths are named as `FSEvents`
    /// resolves them: `/private/var`, not `/var`. `changed` must not drop the watch:
    /// dropping it waits for `changed` to return.
    ///
    /// # Errors
    /// If `FSEvents` can't be loaded, or can't watch `root`.
    pub fn new(root: &Path, changed: impl Fn(Event<'_>) + Send + 'static) -> io::Result<Self> {
        let api = Api::loaded()?;
        let paths = api.paths(root)?;
        let listener: Listener = Box::new(changed);
        let info = Box::into_raw(Box::new(listener));
        let context = Context {
            version: 0,
            info: info.cast(),
            retain: None,
            release: Some(release_listener),
            copy_description: None,
        };
        // SAFETY: `paths` is an array of one string, and the stream copies `context` and
        // owns `info` from here: it frees it with `release_listener` once it's released.
        let stream = unsafe {
            (api.stream_create)(
                ptr::null(),
                events,
                &raw const context,
                paths,
                SINCE_NOW,
                0.0,
                NO_DEFER | FILE_EVENTS,
            )
        };
        // SAFETY: `paths` was made by `Api::paths` and is released once, here; the stream
        // keeps what it needs of it.
        unsafe { (api.release)(paths) };
        if stream.is_null() {
            // SAFETY: no stream took `info`, so nothing else frees it.
            drop(unsafe { Box::from_raw(info) });
            return Err(io::Error::other(format!(
                "FSEvents can't watch {}",
                root.display()
            )));
        }
        // SAFETY: a NUL-terminated label, and no attributes: a serial queue.
        let queue = unsafe { dispatch_queue_create(c"semguard-fsevents".as_ptr(), ptr::null()) };
        let watch = Self { api, stream, queue };
        // SAFETY: the stream is valid and scheduled on no queue yet; `queue` is valid.
        unsafe { (api.set_dispatch_queue)(stream, queue) };
        // SAFETY: the stream is scheduled on a queue, as starting it requires.
        if unsafe { (api.start)(stream) } == 0 {
            return Err(io::Error::other(format!(
                "FSEvents didn't start watching {}",
                root.display()
            )));
        }
        Ok(watch)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the stream and the queue are valid until here, and each is released
        // once. Stopping a stream that didn't start does nothing. Once the stream is
        // invalidated no callback is queued, and draining the queue waits for one that
        // is, so none runs after the watch is dropped.
        unsafe {
            (self.api.stop)(self.stream);
            (self.api.invalidate)(self.stream);
            dispatch_sync_f(self.queue, ptr::null_mut(), drained);
            (self.api.stream_release)(self.stream);
            dispatch_release(self.queue);
        }
    }
}

/// What `FSEvents` calls with each batch of events, on the watch's queue.
unsafe extern "C" fn events(
    _stream: *const c_void,
    info: *mut c_void,
    count: usize,
    paths: *mut c_void,
    flags: *const u32,
    _ids: *const u64,
) {
    // SAFETY: `info` is the listener `Watch::new` gave the stream, freed only once the
    // stream is released, which waits for this callback.
    let listener = unsafe { &*info.cast::<Listener>() };
    // SAFETY: without `kFSEventStreamCreateFlagUseCFTypes`, FSEvents passes `count` C
    // strings and `count` flags.
    let paths = unsafe { std::slice::from_raw_parts(paths.cast::<*const c_char>(), count) };
    // SAFETY: as above.
    let flags = unsafe { std::slice::from_raw_parts(flags, count) };
    // A panic can't unwind into FSEvents; the listener only starts checks early.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        for (path, flag) in paths.iter().zip(flags) {
            if flag & (USER_DROPPED | KERNEL_DROPPED) != 0 {
                listener(Event::Lost);
                continue;
            }
            // SAFETY: each path is a NUL-terminated string FSEvents owns for the call.
            let path = unsafe { CStr::from_ptr(*path) };
            listener(Event::Changed(Path::new(OsStr::from_bytes(
                path.to_bytes(),
            ))));
        }
    }));
}

/// Frees a watch's listener, once its stream is released.
unsafe extern "C" fn release_listener(info: *const c_void) {
    // SAFETY: `info` is the listener `Watch::new` boxed, and FSEvents releases it once.
    drop(unsafe { Box::from_raw(info.cast::<Listener>().cast_mut()) });
}

/// Nothing: what draining a queue runs once what was queued before it has.
extern "C" fn drained(_: *mut c_void) {}

/// `kFSEventStreamEventIdSinceNow`: only what changes from now on.
const SINCE_NOW: u64 = u64::MAX;
/// `kFSEventStreamCreateFlagNoDefer`: the first event of a quiet spell, at once.
const NO_DEFER: u32 = 0x02;
/// `kFSEventStreamCreateFlagFileEvents`: the files that changed, not their directories.
const FILE_EVENTS: u32 = 0x10;
/// `kFSEventStreamEventFlagUserDropped`.
const USER_DROPPED: u32 = 0x02;
/// `kFSEventStreamEventFlagKernelDropped`.
const KERNEL_DROPPED: u32 = 0x04;
/// `kCFStringEncodingUTF8`.
const UTF8: u32 = 0x0800_0100;
/// `RTLD_LAZY | RTLD_LOCAL`.
const LAZY_LOCAL: c_int = 0x1 | 0x4;

/// `FSEventStreamContext`.
#[repr(C)]
struct Context {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    copy_description: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
}

/// `FSEventStreamCallback`.
type Callback =
    unsafe extern "C" fn(*const c_void, *mut c_void, usize, *mut c_void, *const u32, *const u64);

/// What a watch calls of `CoreFoundation` and `CoreServices`, found once per process.
struct Api {
    /// `CFStringCreateWithBytes`.
    string_create: unsafe extern "C" fn(*const c_void, *const u8, isize, u32, u8) -> *const c_void,
    /// `CFArrayCreate`.
    array_create: unsafe extern "C" fn(
        *const c_void,
        *const *const c_void,
        isize,
        *const c_void,
    ) -> *const c_void,
    /// `&kCFTypeArrayCallBacks`.
    array_callbacks: *const c_void,
    /// `CFRelease`.
    release: unsafe extern "C" fn(*const c_void),
    /// `FSEventStreamCreate`.
    stream_create: unsafe extern "C" fn(
        *const c_void,
        Callback,
        *const Context,
        *const c_void,
        u64,
        f64,
        u32,
    ) -> *mut c_void,
    /// `FSEventStreamSetDispatchQueue`.
    set_dispatch_queue: unsafe extern "C" fn(*mut c_void, *mut c_void),
    /// `FSEventStreamStart`.
    start: unsafe extern "C" fn(*mut c_void) -> u8,
    /// `FSEventStreamStop`.
    stop: unsafe extern "C" fn(*mut c_void),
    /// `FSEventStreamInvalidate`.
    invalidate: unsafe extern "C" fn(*mut c_void),
    /// `FSEventStreamRelease`.
    stream_release: unsafe extern "C" fn(*mut c_void),
}

// SAFETY: the functions are thread-safe, and `array_callbacks` points to constant data
// of CoreFoundation, which is never unloaded.
unsafe impl Send for Api {}

// SAFETY: as for `Send`: nothing in it changes.
unsafe impl Sync for Api {}

impl Api {
    /// The API, loaded by the first watch.
    fn loaded() -> io::Result<&'static Self> {
        static API: OnceLock<Result<Api, String>> = OnceLock::new();
        API.get_or_init(Self::load)
            .as_ref()
            .map_err(|err| io::Error::other(format!("loading FSEvents: {err}")))
    }

    fn load() -> Result<Self, String> {
        let foundation =
            library(c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")?;
        let services = library(c"/System/Library/Frameworks/CoreServices.framework/CoreServices")?;
        // SAFETY: each symbol is the C function or the data its field names, of the type
        // the field declares, as Apple's headers declare them.
        unsafe {
            Ok(Self {
                string_create: symbol(foundation, c"CFStringCreateWithBytes")?,
                array_create: symbol(foundation, c"CFArrayCreate")?,
                array_callbacks: symbol(foundation, c"kCFTypeArrayCallBacks")?,
                release: symbol(foundation, c"CFRelease")?,
                stream_create: symbol(services, c"FSEventStreamCreate")?,
                set_dispatch_queue: symbol(services, c"FSEventStreamSetDispatchQueue")?,
                start: symbol(services, c"FSEventStreamStart")?,
                stop: symbol(services, c"FSEventStreamStop")?,
                invalidate: symbol(services, c"FSEventStreamInvalidate")?,
                stream_release: symbol(services, c"FSEventStreamRelease")?,
            })
        }
    }

    /// An array of the one path `root`, for `FSEventStreamCreate`; the caller releases it.
    fn paths(&self, root: &Path) -> io::Result<*const c_void> {
        let bytes = root.as_os_str().as_bytes();
        let length = isize::try_from(bytes.len()).map_err(io::Error::other)?;
        // SAFETY: `bytes` is `length` bytes long; the string copies them.
        let string = unsafe { (self.string_create)(ptr::null(), bytes.as_ptr(), length, UTF8, 0) };
        if string.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} isn't UTF-8", root.display()),
            ));
        }
        let values = [string];
        // SAFETY: one value, which the array retains through CoreFoundation's callbacks.
        let array =
            unsafe { (self.array_create)(ptr::null(), values.as_ptr(), 1, self.array_callbacks) };
        // SAFETY: `string` was made above and is released once, here; the array holds
        // its own reference.
        unsafe { (self.release)(string) };
        if array.is_null() {
            return Err(io::Error::other("CoreFoundation made no array"));
        }
        Ok(array)
    }
}

/// The library at `path`, loaded once and never unloaded.
fn library(path: &CStr) -> Result<*mut c_void, String> {
    // SAFETY: a NUL-terminated path; loading a system framework runs only its own
    // initializers.
    let handle = unsafe { dlopen(path.as_ptr(), LAZY_LOCAL) };
    if handle.is_null() {
        return Err(dl_error(path));
    }
    Ok(handle)
}

/// The address of `name` in the library `handle`, as a `T`.
///
/// # Safety
/// `T` must be a pointer of the type `name` has.
unsafe fn symbol<T>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
    const { assert!(size_of::<T>() == size_of::<*mut c_void>()) };
    // SAFETY: `handle` came from `dlopen`, and `name` is NUL-terminated.
    let address = unsafe { dlsym(handle, name.as_ptr()) };
    if address.is_null() {
        return Err(dl_error(name));
    }
    // SAFETY: the caller's: `T` is a pointer of the symbol's type, the size of `address`.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&address) })
}

/// Why `dlopen` or `dlsym` failed on `what`.
fn dl_error(what: &CStr) -> String {
    // SAFETY: `dlerror` returns a NUL-terminated message, or null if there's none.
    let message = unsafe { dlerror() };
    if message.is_null() {
        return format!("{} not found", what.to_string_lossy());
    }
    // SAFETY: as above; it's valid until the next `dl*` call on this thread.
    unsafe { CStr::from_ptr(message) }
        .to_string_lossy()
        .into_owned()
}

// SAFETY: declared as libSystem's headers declare them; every process links libSystem.
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
    fn dispatch_queue_create(label: *const c_char, attributes: *const c_void) -> *mut c_void;
    fn dispatch_sync_f(queue: *mut c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_release(object: *mut c_void);
}
