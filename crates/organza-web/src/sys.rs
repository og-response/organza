//! What `web/organza.js` does for the program, and nothing else of the browser. The calls are few, and none of them
//! calls the program back.
//!
//! Text goes over as UTF-8, by the address and the length of its bytes. The script reads and writes them before it
//! returns, so nothing of the program is held by it.

macro_rules! calls {
    ($($(#[$doc:meta])* fn $name:ident($($arg:ident: $kind:ty),*) $(-> $out:ty)?;)*) => {
        #[cfg(target_os = "wasi")]
        mod script {
            #[link(wasm_import_module = "organza")]
            unsafe extern "C" {
                $($(#[$doc])* pub fn $name($($arg: $kind),*) $(-> $out)?;)*
            }
        }

        /// Outside of a browser the calls do nothing, so that the tests of the rest run everywhere.
        #[cfg(not(target_os = "wasi"))]
        mod script {
            $($(#[$doc])* pub unsafe fn $name($(_: $kind),*) $(-> $out)? { $(<$out>::default())? })*
        }
    };
}

calls! {
    /// Makes the buffer of the instances, of so many bytes. The one before is gone.
    fn instances(size: usize);
    /// Writes bytes into it.
    fn write_instances(at: usize, bytes: *const u8, size: usize);
    /// Gives an atlas a texture with sides of so many pixels, or none for 0. It has the pixels of the one before if
    /// `keeps` is not 0.
    fn atlas(index: u32, side: usize, keeps: u32);
    /// Writes a rectangle of an atlas.
    fn write_atlas(index: u32, x: usize, y: usize, width: usize, height: usize, bytes: *const u8, size: usize);
    /// Makes the texture of an image: RGBA, premultiplied.
    fn image(number: u32, width: u32, height: u32, bytes: *const u8, size: usize);
    /// Lets go of it.
    fn drop_image(number: u32);
    /// Gives the script a shader that fills a box: the vertex shaders of all of them, and its own fragment shader.
    fn fill(number: u32, vertex: *const u8, vertex_size: usize, fragment: *const u8, fragment_size: usize);
    /// Makes the two textures that a blur is made in, or lets go of them for sizes of 0. See [`BLURRED`].
    fn blurs(width: u32, height: u32, second_width: u32, second_height: u32);
    /// Draws a frame of `calls` calls over a colour. Each has 64 numbers for the shader and 8 for the pass.
    fn draw(numbers: *const f32, passes: *const u32, calls: usize, r: f32, g: f32, b: f32, a: f32);

    /// The number of a font, by the words of CSS for it.
    fn font(css: *const u8, size: usize) -> u32;
    /// Adds a font file under a family, with its weights and its slant in the words of CSS.
    fn add_font(name: *const u8, name_size: usize, weight: *const u8, weight_size: usize, italic: u32,
        bytes: *const u8, size: usize);
    /// How far a font reaches above the baseline, or below it for `below` not 0.
    fn reach(font: u32, below: u32) -> f32;
    /// How wide a text is.
    fn width(font: u32, text: *const u8, size: usize) -> f32;
    /// Draws a text larger by `scale` and further to the right by `shift`, and writes where its pixels are: left, top,
    /// right and bottom. 0 when it has none, or a side longer than `most`.
    fn picture(font: u32, text: *const u8, size: usize, scale: f32, shift: f32, most: usize, bounds: *mut i32) -> u32;
    /// Writes the pixels drawn last: how much each is covered, or their premultiplied colours for `colours` not 0.
    fn pixels(colours: u32, to: *mut u8, size: usize);

    /// Something else than an event gave the page work: the script comes back soon.
    fn wake();
    /// Leaves the program, whose page goes on with the events of the browser.
    fn park();
    /// Gives the browser's tab a title.
    fn title(text: *const u8, size: usize);
    /// The title and the text of a notification, after one another.
    fn notify(number: u32, title: usize, text: *const u8, size: usize);
    /// Puts a text on the clipboard.
    fn copy(text: *const u8, size: usize);
    /// Whether the browser shows dark pages. 0: it does not.
    fn is_dark() -> u32;
}

/// See [`script::instances`].
pub fn instances(size: usize) {
    // SAFETY: only a number goes over.
    unsafe { script::instances(size) }
}

pub fn write_instances(at: usize, bytes: &[u8]) {
    // SAFETY: the bytes are borrowed until it returns.
    unsafe { script::write_instances(at, bytes.as_ptr(), bytes.len()) }
}

pub fn atlas(index: usize, side: usize, keeps: bool) {
    // SAFETY: only numbers go over.
    unsafe { script::atlas(index as u32, side, keeps.into()) }
}

pub fn write_atlas(index: usize, [x, y, width, height]: [usize; 4], bytes: &[u8]) {
    // SAFETY: the bytes are borrowed until it returns.
    unsafe { script::write_atlas(index as u32, x, y, width, height, bytes.as_ptr(), bytes.len()) }
}

pub fn image(number: u32, (width, height): (u32, u32), bytes: &[u8]) {
    // SAFETY: the bytes are borrowed until it returns.
    unsafe { script::image(number, width, height, bytes.as_ptr(), bytes.len()) }
}

pub fn drop_image(number: u32) {
    // SAFETY: only a number goes over.
    unsafe { script::drop_image(number) }
}

/// The numbers of a call for the shader. A browser wants those of two calls 256 bytes apart.
pub type Numbers = [[f32; 4]; 16];

/// Those for the pass: 1 for a turned call and else 0, the number of its image after 0 for none, its scissor, its first
/// instance and how many it has. The first may also be [`COPY`], [`STEP`], or [`FILL`] and one more for a turned call,
/// where the number is that of a shader.
pub type Pass = [u32; 8];

/// Copies the pixels of the scissor from the canvas to the corner of the first texture of a blur.
pub const COPY: u32 = 2;
/// A step of a blur, which reads one of its textures, whose number is that of the image, and fills the scissor in the other.
pub const STEP: u32 = 3;
/// Draws the two halves of a box that a shader fills.
pub const FILL: u32 = 4;
/// The numbers of the two textures of a blur, by which a call draws them as an image.
pub const BLURRED: [u32; 2] = [u32::MAX - 1, u32::MAX];

pub fn fill(number: u32, vertex: &str, fragment: &str) {
    // SAFETY: both texts are borrowed until it returns.
    unsafe { script::fill(number, vertex.as_ptr(), vertex.len(), fragment.as_ptr(), fragment.len()) }
}

/// Gives the textures of a blur these sizes. `None`: there is no blur.
pub fn blurs(sizes: Option<[(u32, u32); 2]>) {
    let [first, second] = sizes.unwrap_or_default();
    // SAFETY: only numbers go over.
    unsafe { script::blurs(first.0, first.1, second.0, second.1) }
}

pub fn draw(numbers: &[Numbers], passes: &[Pass], [r, g, b, a]: [f32; 4]) {
    assert_eq!(numbers.len(), passes.len());
    // SAFETY: both lists are borrowed until it returns, and as long as said.
    unsafe { script::draw(numbers.as_ptr().cast(), passes.as_ptr().cast(), numbers.len(), r, g, b, a) }
}

pub fn font(css: &str) -> u32 {
    // SAFETY: the text is borrowed until it returns.
    unsafe { script::font(css.as_ptr(), css.len()) }
}

pub fn add_font(name: &str, weight: &str, italic: bool, bytes: &[u8]) {
    let ((name, name_size), (weight, weight_size)) = ((name.as_ptr(), name.len()), (weight.as_ptr(), weight.len()));
    // SAFETY: all of it is borrowed until it returns.
    unsafe { script::add_font(name, name_size, weight, weight_size, italic.into(), bytes.as_ptr(), bytes.len()) }
}

/// How far a font reaches above the baseline and below it.
pub fn reach(font: u32) -> [f32; 2] {
    // SAFETY: only numbers go over.
    [0, 1].map(|below| unsafe { script::reach(font, below) })
}

/// How wide a text is.
pub fn width(font: u32, text: &str) -> f32 {
    // SAFETY: the text is borrowed until it returns.
    unsafe { script::width(font, text.as_ptr(), text.len()) }
}

/// Draws a text. Returns where its pixels are, which [`pixels`] gives: left, top, right and bottom.
pub fn picture(font: u32, text: &str, scale: f32, shift: f32, most: usize) -> Option<[i32; 4]> {
    let mut bounds = [0; 4];
    // SAFETY: the text and the numbers are borrowed until it returns, and it writes four of them.
    let is_there = unsafe { script::picture(font, text.as_ptr(), text.len(), scale, shift, most, bounds.as_mut_ptr()) };
    (is_there != 0).then_some(bounds)
}

/// Fills `to` with the pixels of the text drawn last.
pub fn pixels(colours: bool, to: &mut [u8]) {
    // SAFETY: the bytes are borrowed until it returns, and it writes no more than there are.
    unsafe { script::pixels(colours.into(), to.as_mut_ptr(), to.len()) }
}

pub fn wake() {
    // SAFETY: nothing goes over.
    unsafe { script::wake() }
}

/// Leaves the program. What it holds stays.
pub fn park() -> ! {
    // SAFETY: the script throws there, and catches it where it started the program. Nothing on the way is borrowed by
    // what the page still calls.
    unsafe { script::park() };
    std::process::exit(0)
}

pub fn title(text: &str) {
    // SAFETY: the text is borrowed until it returns.
    unsafe { script::title(text.as_ptr(), text.len()) }
}

pub fn notify(number: u32, title: &str, text: &str) {
    let both = [title, text].concat();
    // SAFETY: the text is borrowed until it returns.
    unsafe { script::notify(number, title.len(), both.as_ptr(), both.len()) }
}

pub fn copy(text: &str) {
    // SAFETY: the text is borrowed until it returns.
    unsafe { script::copy(text.as_ptr(), text.len()) }
}

pub fn is_dark() -> bool {
    // SAFETY: nothing goes over.
    unsafe { script::is_dark() != 0 }
}
