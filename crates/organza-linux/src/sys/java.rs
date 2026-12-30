//! The calls between the app and `OrganzaActivity`, which is Java: what Android tells the page, and what the page asks
//! of Android.
//!
//! Java calls the functions of [`natives`] on the thread of the screen. They only pass on what happened. The page has a
//! thread of its own, and calls the static methods of [`asks`] from there. A method that fails says so in the log, and
//! gives nothing.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::sync::OnceLock;

use organza_shell::access_bytes::wish_of;

use super::android::{Window, log_output};
use crate::android::{Happened, tell, tell_and_wait};

/// A reference to an object of Java.
type Object = *mut c_void;
type Method = *mut c_void;

/// The version that has all that is called here, 1.6.
const VERSION: i32 = 0x0001_0006;

/// What a thread calls Java with: a pointer to the table of `JNINativeInterface` in `jni.h`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Env(*const *const [*const c_void; 233]);

/// What calls Java for the whole program: a pointer to the table of `JNIInvokeInterface`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Machine(*const *const [*const c_void; 8]);

// SAFETY: any thread may use it.
unsafe impl Send for Machine {}
// SAFETY: as above.
unsafe impl Sync for Machine {}

/// Declares the functions of a table by their places in it.
macro_rules! places {
    ($table:ident { $($name:ident = $place:literal: fn($($arg:ident: $type:ty),*) $(-> $out:ty)?;)* }) => {
        impl $table {
            $(
                unsafe fn $name(self $(, $arg: $type)*) $(-> $out)? {
                    // SAFETY: the declaration has the signature of the function that `jni.h` has at this place, and the
                    // caller gives it what it asks for.
                    unsafe {
                        let function = (&(**self.0))[$place];
                        type Function = unsafe extern "C" fn($table $(, $type)*) $(-> $out)?;
                        std::mem::transmute::<*const c_void, Function>(function)(self $(, $arg)*)
                    }
                }
            )*
        }
    };
}

places! {
    Env {
        find_class = 6: fn(name: *const c_char) -> Object;
        describe_exception = 16: fn();
        clear_exception = 17: fn();
        new_global = 21: fn(object: Object) -> Object;
        delete_local = 23: fn(object: Object);
        static_method = 113: fn(class: Object, name: *const c_char, signature: *const c_char) -> Method;
        call_object = 116: fn(class: Object, method: Method, args: *const Value) -> Object;
        call_int = 131: fn(class: Object, method: Method, args: *const Value) -> i32;
        call_long = 134: fn(class: Object, method: Method, args: *const Value) -> i64;
        call_float = 137: fn(class: Object, method: Method, args: *const Value) -> f32;
        call_nothing = 143: fn(class: Object, method: Method, args: *const Value);
        new_string = 163: fn(units: *const u16, count: i32) -> Object;
        string_length = 164: fn(string: Object) -> i32;
        register = 215: fn(class: Object, natives: *const Native, count: i32) -> i32;
        string_region = 220: fn(string: Object, start: i32, count: i32, to: *mut u16);
        has_exception = 228: fn() -> u8;
        new_buffer = 229: fn(bytes: *mut c_void, size: i64) -> Object;
    }
}

places! {
    Machine {
        attach = 4: fn(env: *mut Env, options: *const c_void) -> i32;
        detach = 5: fn() -> i32;
        env = 6: fn(env: *mut Env, version: i32) -> i32;
    }
}

/// An argument, as `jvalue` holds it.
#[repr(C)]
#[derive(Clone, Copy)]
union Value {
    whole: i32,
    real: f32,
    object: Object,
    long: i64,
}

/// A function that Java calls, as `JNINativeMethod` holds it.
#[repr(C)]
struct Native {
    name: *const c_char,
    signature: *const c_char,
    function: *const c_void,
}

/// The class, and what is called of it.
struct Java {
    machine: Machine,
    class: Object,
    methods: Vec<Method>,
}

// SAFETY: a global reference and the numbers of methods are good on every thread.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// This thread, as Java knows it, for as long as it runs.
struct Attached(Env, Machine);

impl Drop for Attached {
    fn drop(&mut self) {
        // SAFETY: the thread was attached by this, and calls Java no more.
        unsafe { self.1.detach() };
    }
}

fn env(java: &Java) -> Env {
    thread_local! {
        static ATTACHED: Attached = {
            let machine = JAVA.get().expect("Java, which was there for the caller").machine;
            let mut env = Env(ptr::null());
            // SAFETY: the place for the answer is good, and a thread needs no options.
            let failed = unsafe { machine.attach(&mut env, ptr::null()) };
            assert_eq!(failed, 0, "Java does not know this thread");
            Attached(env, machine)
        };
    }
    let mut env = Env(ptr::null());
    // SAFETY: the place for the answer is good.
    if unsafe { java.machine.env(&mut env, VERSION) } == 0 { env } else { ATTACHED.with(|attached| attached.0) }
}

/// What a method takes.
trait Give {
    const SIGNATURE: &'static str;
    /// The value, and whether it is an object made for the call.
    fn give(&mut self, env: Env) -> (Value, bool);
}

/// What a method gives.
trait Take: Default {
    const SIGNATURE: &'static str;
    /// # Safety
    ///
    /// The method is one of the class, takes `args` and gives this.
    unsafe fn call(env: Env, class: Object, method: Method, args: *const Value) -> Self;
}

impl Give for i32 {
    const SIGNATURE: &'static str = "I";
    fn give(&mut self, _: Env) -> (Value, bool) {
        (Value { whole: *self }, false)
    }
}

impl Give for bool {
    const SIGNATURE: &'static str = "Z";
    fn give(&mut self, _: Env) -> (Value, bool) {
        (Value { whole: (*self).into() }, false)
    }
}

impl Give for f32 {
    const SIGNATURE: &'static str = "F";
    fn give(&mut self, _: Env) -> (Value, bool) {
        (Value { real: *self }, false)
    }
}

impl Give for &str {
    const SIGNATURE: &'static str = "Ljava/lang/String;";
    fn give(&mut self, env: Env) -> (Value, bool) {
        let units: Vec<u16> = self.encode_utf16().collect();
        // SAFETY: the units are as many as said, and are copied.
        (Value { object: unsafe { env.new_string(units.as_ptr(), units.len() as i32) } }, true)
    }
}

/// Bytes that the method reads, or writes, before it returns.
impl Give for &mut [u8] {
    const SIGNATURE: &'static str = "Ljava/nio/ByteBuffer;";
    fn give(&mut self, env: Env) -> (Value, bool) {
        // SAFETY: the bytes are borrowed until the method returns, and it does not keep the buffer.
        (Value { object: unsafe { env.new_buffer(self.as_mut_ptr().cast(), self.len() as i64) } }, true)
    }
}

impl Take for () {
    const SIGNATURE: &'static str = "V";
    unsafe fn call(env: Env, class: Object, method: Method, args: *const Value) {
        // SAFETY: the caller vouches for it.
        unsafe { env.call_nothing(class, method, args) }
    }
}

impl Take for i32 {
    const SIGNATURE: &'static str = "I";
    unsafe fn call(env: Env, class: Object, method: Method, args: *const Value) -> i32 {
        // SAFETY: as above.
        unsafe { env.call_int(class, method, args) }
    }
}

impl Take for i64 {
    const SIGNATURE: &'static str = "J";
    unsafe fn call(env: Env, class: Object, method: Method, args: *const Value) -> i64 {
        // SAFETY: as above.
        unsafe { env.call_long(class, method, args) }
    }
}

impl Take for f32 {
    const SIGNATURE: &'static str = "F";
    unsafe fn call(env: Env, class: Object, method: Method, args: *const Value) -> f32 {
        // SAFETY: as above.
        unsafe { env.call_float(class, method, args) }
    }
}

impl Take for Option<String> {
    const SIGNATURE: &'static str = "Ljava/lang/String;";
    unsafe fn call(env: Env, class: Object, method: Method, args: *const Value) -> Option<String> {
        // SAFETY: as above. What the method gives is ours to delete.
        unsafe {
            let string = env.call_object(class, method, args);
            // After an exception there is none.
            let text = (!string.is_null()).then(|| text_of(env, string));
            env.delete_local(string);
            text
        }
    }
}

/// The characters of `string`, and none for null.
///
/// # Safety
///
/// It is a string of Java or null, and `env` is that of this thread.
unsafe fn text_of(env: Env, string: Object) -> String {
    if string.is_null() {
        return String::new();
    }
    // SAFETY: the caller vouches for the string, and there is room for as many units as it has.
    unsafe {
        let mut units = vec![0; env.string_length(string) as usize];
        env.string_region(string, 0, units.len() as i32, units.as_mut_ptr());
        String::from_utf16_lossy(&units)
    }
}

/// Says in the log what went wrong in Java, if something did.
fn describe(env: Env) -> bool {
    // SAFETY: these may be called at any time.
    unsafe {
        let failed = env.has_exception() != 0;
        if failed {
            env.describe_exception();
            env.clear_exception();
        }
        failed
    }
}

fn call<T: Take>(number: usize, args: &mut [&mut dyn FnMut(Env) -> (Value, bool)]) -> T {
    let Some(java) = JAVA.get() else { return T::default() };
    let env = env(java);
    let given: Vec<(Value, bool)> = args.iter_mut().map(|give| give(env)).collect();
    let values: Vec<Value> = given.iter().map(|&(value, _)| value).collect();
    // SAFETY: the method was found by the signature that these arguments and this answer have.
    let answer = unsafe { T::call(env, java.class, java.methods[number], values.as_ptr()) };
    let failed = describe(env);
    for (value, _) in given.iter().filter(|(_, is_made)| *is_made) {
        // SAFETY: the object was made above, for this call.
        unsafe { env.delete_local(value.object) };
    }
    if failed { T::default() } else { answer }
}

/// Declares the static methods of `OrganzaActivity`, which have the same names there.
macro_rules! asks {
    ($($(#[$doc:meta])* fn $name:ident($($arg:ident: $type:ty),*) -> $out:ty;)*) => {
        #[expect(non_camel_case_types, reason = "these are the names of the methods")]
        #[derive(Clone, Copy)]
        enum Number { $($name),* }

        /// The names and the signatures of the methods, in the order of their numbers.
        fn signatures() -> Vec<(&'static str, String)> {
            vec![$((
                stringify!($name),
                {
                    let args: &[&str] = &[$(<$type as Give>::SIGNATURE),*];
                    args.concat()
                },
                <$out as Take>::SIGNATURE,
            )),*].into_iter().map(|(name, args, out)| (name, format!("({args}){out}"))).collect()
        }

        $(
            $(#[$doc])*
            pub fn $name($(mut $arg: $type),*) -> $out {
                call(Number::$name as usize, &mut [$(&mut |env| $arg.give(env)),*])
            }
        )*
    };
}

asks! {
    /// Adds a font file of the app under the name of its family, with its first and last weight.
    fn add(name: &str, first: i32, last: i32, italic: bool, file: &mut [u8]) -> ();
    /// The number of the font of `family`, empty for the system's own, at `size` pixels to an em.
    fn font(family: &str, weight: i32, italic: bool, size: f32) -> i32;
    /// How far a font reaches above the baseline, or below it.
    fn reach(font: i32, below: bool) -> f32;
    /// How wide a text is.
    fn width(font: i32, text: &str) -> f32;
    /// Draws a text larger by `scale` and further to the right by `shift`. The answer has the bounds of its pixels, each
    /// in 16 bits from the highest down: left, top, right and bottom. 0 when it has none, or a side longer than `most`.
    fn picture(font: i32, text: &str, scale: f32, shift: f32, most: i32) -> i64;
    /// Opens a picture file and makes it cover a box. The answer has the width and the height, each in 32 bits, and is 0
    /// for one that cannot be read.
    fn open(path: &str, width: i32, height: i32) -> i64;
    /// Writes the pixels of the picture that was made last on this thread: red, green, blue and alpha, premultiplied.
    fn pixels(to: &mut [u8]) -> ();
    /// Whether the system shows dark apps, as 1.
    fn dark() -> i32;
    /// Says which colour the page has, for the edges around it: alpha, red, green and blue from the highest bits down.
    fn paint(colour: i32) -> ();
    /// Shows the keyboard, or hides it.
    fn keyboard(shows: bool) -> ();
    /// What was copied last.
    fn copied() -> Option<String>;
    /// Copies a text.
    fn copy(text: &str) -> ();
    /// Gives the services such as TalkBack the nodes of the page, as `AccessBytes` makes them.
    fn read(nodes: &mut [u8]) -> ();
    /// Leaves the app, as the back key does.
    fn leave() -> ();
}

unsafe extern "C" {
    /// The program's own `main`: an app for Android is an ordinary program that Java loads as a library.
    fn main(count: i32, words: *const *const c_char) -> i32;
}

/// The functions that Java calls, all of them static methods.
mod natives {
    use super::*;

    pub extern "C" fn start(_: Env, _: Object) {
        static STARTED: OnceLock<()> = OnceLock::new();
        if STARTED.set(()).is_err() {
            return;
        }
        log_output();
        let run = || {
            // SAFETY: the program is called once, without words.
            let status = unsafe { main(0, [ptr::null()].as_ptr()) };
            std::process::exit(status)
        };
        // The first thread of a program has as much for its stack.
        std::thread::Builder::new()
            .name("organza".into())
            .stack_size(8 << 20)
            .spawn(run)
            .expect("a thread for the app");
    }

    pub extern "C" fn place(env: Env, _: Object, surface: Object, width: i32, height: i32, density: f32) {
        // SAFETY: the surface is one of Java or null, and this is its thread.
        let window = unsafe { Window::of(env, surface) };
        let is_gone = window.is_none();
        let happened = Happened::Placed { window, size: (width.max(0) as u32, height.max(0) as u32), density };
        // The system takes the window away when this returns.
        if is_gone { tell_and_wait(happened) } else { tell(happened) }
    }

    pub extern "C" fn touch(_: Env, _: Object, what: i32, x: f32, y: f32) {
        tell(Happened::Touch(what, x, y));
    }

    pub extern "C" fn mouse(_: Env, _: Object, what: i32, x: f32, y: f32) {
        tell(Happened::Mouse(what, x, y));
    }

    pub extern "C" fn key(_: Env, _: Object, code: i32, character: i32, held: i32) {
        tell(Happened::Key(code, character, held));
    }

    pub extern "C" fn type_text(env: Env, _: Object, text: Object) {
        // SAFETY: it is a string, and this is its thread.
        tell(Happened::Typed(unsafe { text_of(env, text) }));
    }

    pub extern "C" fn compose(env: Env, _: Object, text: Object) {
        // SAFETY: as above.
        tell(Happened::Composed(unsafe { text_of(env, text) }));
    }

    pub extern "C" fn seen(_: Env, _: Object, is_seen: u8) {
        tell(Happened::Seen(is_seen != 0));
    }

    pub extern "C" fn focus(_: Env, _: Object, has_keyboard: u8) {
        tell(Happened::Focus(has_keyboard != 0));
    }

    pub extern "C" fn listened(_: Env, _: Object, is_so: u8) {
        tell(Happened::Listened(is_so != 0));
    }

    pub extern "C" fn wish(env: Env, _: Object, id: i64, what: i32, number: f32, text: Object) {
        // SAFETY: it is a string or null, and this is its thread.
        let text = unsafe { text_of(env, text) };
        tell(Happened::Wished(id as u64, wish_of(what as u32, number.into(), text)));
    }
}

fn register(env: Env, class: Object) -> bool {
    let native = |name: &'static CStr, signature: &'static CStr, function| Native {
        name: name.as_ptr(),
        signature: signature.as_ptr(),
        function,
    };
    let all = [
        native(c"start", c"()V", natives::start as *const c_void),
        native(c"place", c"(Landroid/view/Surface;IIF)V", natives::place as *const c_void),
        native(c"touch", c"(IFF)V", natives::touch as *const c_void),
        native(c"mouse", c"(IFF)V", natives::mouse as *const c_void),
        native(c"key", c"(III)V", natives::key as *const c_void),
        native(c"type", c"(Ljava/lang/String;)V", natives::type_text as *const c_void),
        native(c"compose", c"(Ljava/lang/String;)V", natives::compose as *const c_void),
        native(c"seen", c"(Z)V", natives::seen as *const c_void),
        native(c"focus", c"(Z)V", natives::focus as *const c_void),
        native(c"listened", c"(Z)V", natives::listened as *const c_void),
        native(c"wish", c"(JIFLjava/lang/String;)V", natives::wish as *const c_void),
    ];
    // SAFETY: the functions have the signatures that are said, and the names live as long as the program.
    unsafe { env.register(class, all.as_ptr(), all.len() as i32) == 0 }
}

/// Java calls this when `OrganzaActivity` loads the program.
#[unsafe(no_mangle)]
pub extern "C" fn JNI_OnLoad(machine: Machine, _: *const c_void) -> i32 {
    let mut env = Env(ptr::null());
    // SAFETY: this is the thread that loads the library, so Java knows it. The names end with a zero.
    unsafe {
        if machine.env(&mut env, VERSION) != 0 {
            return -1;
        }
        let class = env.find_class(c"org/organza/OrganzaActivity".as_ptr());
        if describe(env) || !register(env, class) {
            return -1;
        }
        let find = |(name, signature): (&str, String)| {
            let [name, signature] = [name, &signature].map(|text| CString::new(text).expect("a name"));
            env.static_method(class, name.as_ptr(), signature.as_ptr())
        };
        let methods = signatures().into_iter().map(find).collect::<Vec<_>>();
        if describe(env) || methods.contains(&ptr::null_mut()) {
            return -1;
        }
        _ = JAVA.set(Java { machine, class: env.new_global(class), methods });
    }
    VERSION
}

/// The bounds that [`picture`] answers with.
pub fn bounds(answer: i64) -> Option<[i32; 4]> {
    let part = |shift: u32| i32::from((answer >> shift) as i16);
    (answer != 0).then(|| [part(48), part(32), part(16), part(0)])
}

/// How much each pixel is covered, or its colours, from the pixels that were made last.
pub fn write_pixels(colours: bool, to: &mut [u8]) {
    if colours {
        return pixels(to);
    }
    let mut all = vec![0; to.len() * 4];
    pixels(&mut all);
    for (to, [.., alpha]) in to.iter_mut().zip(all.as_chunks::<4>().0) {
        *to = *alpha;
    }
}

/// The bytes that `Window::of` reads a surface with: the environment as the libraries of Android take it.
impl Env {
    pub fn raw(self) -> *const c_void {
        self.0.cast()
    }
}
