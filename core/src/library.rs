use crate::avm1::{PropertyMap as Avm1PropertyMap, PropertyMap};
use crate::avm2::{Class as Avm2Class, ClassWeak as Avm2ClassWeak, Domain as Avm2Domain};
use crate::backend::audio::SoundHandle;
use crate::character::Character;

use crate::display_object::{Bitmap, Graphic, MorphShape, Text};
use crate::font::{Font, FontDescriptor, FontLike, FontQuery, FontType};
use crate::prelude::*;
use crate::string::AvmString;
use crate::tag_utils::{SwfMovie, SwfMovieData};
use gc_arena::collect::Trace;
use gc_arena::{Collect, Finalization, Gc, Mutation};
use ruffle_render::backend::RenderBackend;
use ruffle_render::bitmap::BitmapHandle;
use ruffle_render::utils::remove_invalid_jpeg_data;
use ruffle_wstr::{WStr, WString};

use crate::backend::ui::{FontDefinition, UiBackend};
use crate::font::DefaultFont;
use fnv::{FnvHashMap, FnvHashSet};
use std::collections::HashMap;
use std::ptr::NonNull;

// Timffle: movie libraries and the class→symbol registry no longer keep their
// movies alive on their own.
//
// Upstream, `MovieLibraries` is a strong map and nothing ever removes an entry,
// so every SWF a game ever loads (panels, maps, effects) stays in memory for
// the whole session together with its parsed shapes, bitmaps, fonts, sounds,
// classes and `ApplicationDomain`. The values point back at their key (every
// character, `Graphic`/`MovieClip` shared data, `TranslationUnit`, `Script`
// and class carries the `SwfMovie`), so a plain weak key would never die.
//
// Instead the maps are *ephemerons*: the collector traces a key weakly and
// traces the value only when marking has found the key through some other
// path. This happens in a finalization pass over the fully marked arena (see
// `Library::finalize_round` and `Player::gc_step`):
//
//   1. an entry whose movie is otherwise reachable gets its value traced
//      ("resurrected"); that may reach other movies (parent domains, super
//      classes, symbols registered on a class of another movie), so the pass
//      repeats until nothing changes;
//   2. the remaining entries belong to movies nothing references any more;
//      they are removed before sweeping starts, so no dangling pointer ever
//      survives into the next mutation.
//
// What a SWF can observe is unchanged: content that is still referenced by a
// `Loader`, `LoaderInfo`, `ApplicationDomain`, a display object or a class
// keeps its library, `new SymbolClass()` keeps working on it, and every load
// still gets its own fresh library, classes and statics.

/// A symbol registered through `SymbolClass` for one class.
struct ClassSymbolEntry<'gc> {
    /// The class, traced weakly: the entry lives exactly as long as the class.
    class: Avm2ClassWeak<'gc>,

    /// The movie the symbol belongs to. Not traced on its own: it is kept
    /// alive in `finalize_round` while the class is alive and the entry is
    /// removed before sweeping otherwise.
    movie: SwfMovie<'gc>,

    symbol: CharacterId,

    /// Set in the current finalization pass once the class was found alive.
    live: bool,
}

unsafe impl<'gc> Collect<'gc> for ClassSymbolEntry<'gc> {
    fn trace<T: Trace<'gc>>(&self, cc: &mut T) {
        self.class.trace(cc);
        self.movie.downgrade().trace(cc);
    }
}

/// The mappings between class objects and library characters defined by
/// `SymbolClass`.
pub struct Avm2ClassRegistry<'gc> {
    /// A list of AVM2 class objects and the character IDs they are expected to
    /// instantiate, keyed by class pointer. Entries are dropped when their
    /// class dies (see the module comment).
    class_map: HashMap<*const (), ClassSymbolEntry<'gc>>,
}

unsafe impl<'gc> Collect<'gc> for Avm2ClassRegistry<'gc> {
    fn trace<T: Trace<'gc>>(&self, cc: &mut T) {
        for entry in self.class_map.values() {
            entry.trace(cc);
        }
    }
}

impl Default for Avm2ClassRegistry<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'gc> Avm2ClassRegistry<'gc> {
    pub fn new() -> Self {
        Self {
            class_map: HashMap::new(),
        }
    }

    /// Retrieve the library symbol for a given AVM2 class object.
    ///
    /// A value of `None` indicates that this AVM2 class is not associated with
    /// a library symbol.
    pub fn class_symbol(&self, class_def: Avm2Class<'gc>) -> Option<(SwfMovie<'gc>, CharacterId)> {
        self.class_map
            .get(&class_def.as_ptr())
            .map(|entry| (entry.movie, entry.symbol))
    }

    /// One finalization pass. Returns `true` when a movie was newly kept alive
    /// for a live class, in which case marking must resume before the next pass.
    fn finalize_round(&mut self, fc: &Finalization<'gc>) -> bool {
        let mut changed = false;
        for entry in self.class_map.values_mut() {
            if entry.live || entry.class.is_dead(fc) {
                continue;
            }
            entry.live = true;
            if entry.movie.is_dead(fc) {
                entry.movie.resurrect(fc);
                changed = true;
            }
        }
        changed
    }

    /// Remove the entries of dead classes and reset for the next cycle.
    fn finalize_purge(&mut self) {
        self.class_map
            .retain(|_, entry| std::mem::take(&mut entry.live));
    }

    /// Associate an AVM2 class definition with a given library symbol.
    pub fn set_class_symbol(
        &mut self,
        class_def: Avm2Class<'gc>,
        movie: SwfMovie<'gc>,
        symbol: CharacterId,
    ) {
        if let Some(old) = self.class_map.get(&class_def.as_ptr()) {
            if SwfMovie::ptr_eq(&movie, &old.movie) && symbol != old.symbol {
                // Flash player actually allows using the same class in multiple SymbolClass
                // entries in the same swf, with *different* symbol ids. Whichever one
                // is processed first will *win*, and the second one will be ignored.
                // We still log a warning, since we wouldn't expect this to happen outside
                // of deliberately crafted SWFs.
                tracing::warn!(
                    "Tried to overwrite class {:?} id={:?} with symbol id={:?} from same movie",
                    class_def,
                    old.symbol,
                    symbol,
                );
            }
            // If we're trying to overwrite the class with a symbol from a *different* SwfMovie,
            // then just ignore it. This handles the case where a Loader has a class that shadows
            // a class in the main swf (possibly with a different ApplicationDomain). This will
            // result in the original class from the parent being used, even when the child swf
            // instantiates the clip on the timeline.
            return;
        }
        self.class_map.insert(
            class_def.as_ptr(),
            ClassSymbolEntry {
                class: class_def.downgrade(),
                movie,
                symbol,
                live: false,
            },
        );
    }
}

/// Symbol library for a single given SWF.
#[derive(Collect)]
#[collect(no_drop)]
pub struct MovieLibrary<'gc> {
    swf: SwfMovie<'gc>,
    characters: HashMap<CharacterId, Character<'gc>>,
    export_characters: Avm1PropertyMap<'gc, CharacterId>,
    imported_assets: HashMap<AvmString<'gc>, CharacterId>,
    jpeg_tables: Option<Vec<u8>>,
    fonts: FontMap<'gc>,
    avm2_domain: Option<Avm2Domain<'gc>>,
}

impl<'gc> MovieLibrary<'gc> {
    pub fn new(swf: SwfMovie<'gc>) -> Self {
        Self {
            swf,
            characters: HashMap::new(),
            imported_assets: HashMap::new(),
            export_characters: Avm1PropertyMap::new(),
            jpeg_tables: None,
            fonts: Default::default(),
            avm2_domain: None,
        }
    }

    /// Registers a character; returns `true` if successful, or `false` if a character with
    /// the given ID already exists.
    pub fn register_character(&mut self, id: CharacterId, character: Character<'gc>) -> bool {
        use std::collections::hash_map::Entry;
        match self.characters.entry(id) {
            Entry::Vacant(e) => {
                if let Character::Font(font) = character {
                    self.fonts.register(font);
                }
                e.insert(character);
                true
            }
            Entry::Occupied(_) => {
                tracing::error!("Character ID collision: Tried to register ID {} twice", id);
                false
            }
        }
    }

    /// Registers an export name for a given character ID.
    /// This character will then be instantiable from AVM1.
    pub fn register_export(&mut self, id: CharacterId, export_name: AvmString<'gc>) {
        let character_exists = self.contains_character(id);
        debug_assert!(character_exists);
        if !character_exists {
            tracing::error!(
                "Tried to register export '{export_name}' for a non-existent character {id}"
            );
            return;
        }

        self.export_characters.insert(export_name, id, false);
    }

    pub fn register_font_name(&mut self, character_id: u16, font_name: &str) {
        let Some(Character::Font(font)) = self.character_by_id(character_id) else {
            return;
        };

        let descriptor = FontDescriptor::from_parts(
            font_name,
            font.descriptor().bold(),
            font.descriptor().italic(),
        );
        self.fonts.register_with_descriptor(font, &descriptor);
    }

    pub fn characters(&self) -> &HashMap<CharacterId, Character<'gc>> {
        &self.characters
    }

    pub fn export_characters(&self) -> &PropertyMap<'gc, CharacterId> {
        &self.export_characters
    }

    pub fn contains_character(&self, id: CharacterId) -> bool {
        self.characters.contains_key(&id)
    }

    pub fn character_by_id(&self, id: CharacterId) -> Option<Character<'gc>> {
        self.characters.get(&id).copied()
    }

    pub fn character_by_export_name(&self, name: &WStr) -> Option<(CharacterId, Character<'gc>)> {
        if let Some(id) = self.export_characters.get(name, false)
            && let Some(character) = self.characters.get(id)
        {
            return Some((*id, *character));
        }
        None
    }

    pub fn character_id_by_import_name(&self, name: &WStr) -> Option<CharacterId> {
        self.imported_assets.get(name).copied()
    }

    pub fn register_import(&mut self, name: AvmString<'gc>, id: CharacterId) {
        self.imported_assets.insert(name, id);
    }

    /// Instantiates the library item with the given character ID into a display object.
    /// The object must then be post-instantiated before being used.
    pub fn instantiate_by_id(
        &self,
        id: CharacterId,
        mc: &Mutation<'gc>,
    ) -> Option<DisplayObject<'gc>> {
        if let Some(&character) = self.characters.get(&id) {
            self.instantiate_display_object(id, character, mc)
        } else {
            tracing::error!("Tried to instantiate a non-registered character ID {id}");
            None
        }
    }

    /// Instantiates the library item with the given export name into a display object.
    /// The object must then be post-instantiated before being used.
    pub fn instantiate_by_export_name(
        &self,
        export_name: &WStr,
        mc: &Mutation<'gc>,
    ) -> Option<DisplayObject<'gc>> {
        if let Some((id, character)) = self.character_by_export_name(export_name) {
            self.instantiate_display_object(id, character, mc)
        } else {
            tracing::error!("Tried to instantiate a non-registered character {export_name}");
            None
        }
    }

    /// Instantiates the given character into a display object.
    /// The object must then be post-instantiated before being used.
    fn instantiate_display_object(
        &self,
        id: CharacterId,
        character: Character<'gc>,
        mc: &Mutation<'gc>,
    ) -> Option<DisplayObject<'gc>> {
        match character {
            Character::Bitmap(bitmap) => {
                let avm2_class = bitmap.avm2_class();
                let bitmap = bitmap.compressed().decode().unwrap();
                let bitmap = Bitmap::new(mc, id, bitmap, self.swf);
                bitmap.set_avm2_bitmapdata_class(mc, avm2_class);
                Some(bitmap.instantiate(mc).into())
            }
            Character::EditText(edit_text) => Some(edit_text.instantiate(mc).into()),
            Character::Graphic(graphic) => Some(graphic.instantiate(mc).into()),
            Character::MorphShape(morph_shape) => Some(morph_shape.instantiate(mc).into()),
            Character::MovieClip(movie_clip) => Some(movie_clip.instantiate(mc).into()),
            Character::Avm1Button(button) => Some(button.instantiate(mc).into()),
            Character::Avm2Button(button) => Some(button.instantiate(mc).into()),
            Character::Text(text) => Some(text.instantiate(mc).into()),
            Character::Video(video) => Some(video.instantiate(mc).into()),
            _ => {
                // Cannot instantiate non-display object
                None
            }
        }
    }

    pub fn get_font(&self, id: CharacterId) -> Option<Font<'gc>> {
        if let Some(&Character::Font(font)) = self.characters.get(&id) {
            Some(font)
        } else {
            None
        }
    }

    pub fn embedded_fonts(&self) -> Vec<Font<'gc>> {
        self.fonts.all()
    }

    /// Returns the `Graphic` with the given character ID.
    /// Returns `None` if the ID does not exist or is not a `Graphic`.
    pub fn get_graphic(&self, id: CharacterId) -> Option<Graphic<'gc>> {
        if let Some(&Character::Graphic(graphic)) = self.characters.get(&id) {
            Some(graphic)
        } else {
            None
        }
    }

    /// Returns the `MorphShape` with the given character ID.
    /// Returns `None` if the ID does not exist or is not a `MorphShape`.
    pub fn get_morph_shape(&self, id: CharacterId) -> Option<MorphShape<'gc>> {
        if let Some(&Character::MorphShape(morph_shape)) = self.characters.get(&id) {
            Some(morph_shape)
        } else {
            None
        }
    }

    pub fn get_sound(&self, id: CharacterId) -> Option<SoundHandle> {
        if let Some(Character::Sound(sound)) = self.characters.get(&id) {
            Some(*sound)
        } else {
            None
        }
    }

    /// Returns the `Text` with the given character ID.
    /// Returns `None` if the ID does not exist or is not a `Text`.
    pub fn get_text(&self, id: CharacterId) -> Option<Text<'gc>> {
        if let Some(&Character::Text(text)) = self.characters.get(&id) {
            Some(text)
        } else {
            None
        }
    }

    pub fn set_jpeg_tables(&mut self, data: &[u8]) {
        if self.jpeg_tables.is_some() {
            // SWF spec says there should only be one JPEGTables tag.
            // TODO: What is the behavior when there are multiples?
            tracing::warn!("SWF contains multiple JPEGTables tags");
            return;
        }
        // Some SWFs have a JPEGTables tag with 0 length; ignore these.
        // (Does this happen when there is only a single DefineBits tag?)
        self.jpeg_tables = if data.is_empty() {
            None
        } else {
            Some(remove_invalid_jpeg_data(data).to_vec())
        }
    }

    pub fn jpeg_tables(&self) -> Option<&[u8]> {
        self.jpeg_tables.as_ref().map(|data| &data[..])
    }

    pub fn set_avm2_domain(&mut self, avm2_domain: Avm2Domain<'gc>) {
        self.avm2_domain = Some(avm2_domain);
    }

    /// Get the AVM2 domain this movie runs under.
    ///
    /// Note that the presence of an AVM2 domain does *not* indicate that this
    /// movie provides AVM2 code. For example, a movie may have been loaded by
    /// AVM2 code into a particular domain, even though it turned out to be
    /// an AVM1 movie, and thus this domain is unused.
    pub fn avm2_domain(&self) -> Avm2Domain<'gc> {
        self.avm2_domain.unwrap()
    }

    pub fn try_avm2_domain(&self) -> Option<Avm2Domain<'gc>> {
        self.avm2_domain
    }
}

pub struct MovieLibrarySource<'a, 'gc> {
    pub library: &'a MovieLibrary<'gc>,
}

impl ruffle_render::bitmap::BitmapSource for MovieLibrarySource<'_, '_> {
    fn bitmap_size(&self, id: u16) -> Option<ruffle_render::bitmap::BitmapSize> {
        if let Some(Character::Bitmap(bitmap)) = self.library.characters.get(&id) {
            Some(bitmap.compressed().size())
        } else {
            None
        }
    }

    fn bitmap_handle(&self, id: u16, backend: &mut dyn RenderBackend) -> Option<BitmapHandle> {
        let Some(Character::Bitmap(bitmap)) = self.library.characters.get(&id) else {
            return None;
        };

        match bitmap.bitmap_handle(backend) {
            Ok(handle) => Some(handle),
            Err(e) => {
                tracing::error!("Failed to register bitmap character {id}: {e}");
                None
            }
        }
    }
}

/// The collector's handle on one `MovieLibrary` (see the module comment).
///
/// Nothing traces the anchor on its own: it is white at the end of every mark
/// phase, and `Library::finalize_round` resurrects it when the library's movie
/// is reachable. Only then is the library's content traced, through this
/// pointer. An anchor that is not resurrected is dropped by the sweep, and its
/// entry has already been removed by then, so the pointer is never read again.
struct LibraryAnchor<'gc> {
    library: NonNull<MovieLibrary<'gc>>,
}

unsafe impl<'gc> Collect<'gc> for LibraryAnchor<'gc> {
    fn trace<T: Trace<'gc>>(&self, cc: &mut T) {
        // SAFETY: the pointee is owned by the `LibraryEntry` that owns this
        // anchor. The entry is only removed while its anchor is dead, and a
        // dead anchor is never traced; see `LibraryEntry`.
        unsafe { self.library.as_ref().trace(cc) }
    }
}

/// One movie's library plus the bookkeeping that lets it die.
struct LibraryEntry<'gc> {
    /// The key. Traced weakly, so marking tells us whether anything else
    /// still references the movie.
    movie: SwfMovie<'gc>,

    /// The library itself, heap-allocated so its address is stable for the
    /// anchor. Owned by this entry (freed in `Drop`); only ever accessed
    /// through this raw pointer or through the anchor's copy of it.
    library: NonNull<MovieLibrary<'gc>>,

    /// Allocated lazily in the first finalization pass that finds the movie
    /// alive (allocation needs a `Mutation`, which the plain accessors do not
    /// have). Not traced strongly by anyone; see `LibraryAnchor`.
    anchor: Option<Gc<'gc, LibraryAnchor<'gc>>>,

    /// Set in the current finalization pass once the movie was found alive.
    live: bool,
}

impl<'gc> LibraryEntry<'gc> {
    fn new(movie: SwfMovie<'gc>) -> Self {
        Self {
            movie,
            library: NonNull::from(Box::leak(Box::new(MovieLibrary::new(movie)))),
            anchor: None,
            live: false,
        }
    }

    fn library(&self) -> &MovieLibrary<'gc> {
        // SAFETY: owned by `self`, freed only in `Drop`; exclusive access goes
        // through `library_mut(&mut self)`.
        unsafe { self.library.as_ref() }
    }

    fn library_mut(&mut self) -> &mut MovieLibrary<'gc> {
        // SAFETY: as above. The collector reads the library through the anchor
        // only while no mutation is running, so there is no aliasing `&mut`.
        unsafe { self.library.as_mut() }
    }
}

impl Drop for LibraryEntry<'_> {
    fn drop(&mut self) {
        // SAFETY: created by `Box::leak` in `new`, dropped exactly once here.
        // `MovieLibrary` only owns plain data and `Gc` *pointers*; dropping it
        // dereferences nothing in the arena.
        unsafe { drop(Box::from_raw(self.library.as_ptr())) }
    }
}

unsafe impl<'gc> Collect<'gc> for LibraryEntry<'gc> {
    fn trace<T: Trace<'gc>>(&self, cc: &mut T) {
        // Only the key, weakly. The library's content is traced through the
        // anchor once the key is known to be alive.
        self.movie.downgrade().trace(cc);
    }
}

struct MovieLibraries<'gc> {
    /// Keyed by movie pointer. An entry is removed in the collection cycle in
    /// which the movie becomes unreachable, before the sweep frees it, so the
    /// address can never be reused while a stale entry exists.
    entries: HashMap<*const SwfMovieData, LibraryEntry<'gc>>,

    /// `DefineSound` handles of libraries that were purged, waiting to be
    /// given back to the audio backend by the player.
    released_sounds: Vec<SoundHandle>,
}

unsafe impl<'gc> Collect<'gc> for MovieLibraries<'gc> {
    fn trace<T: Trace<'gc>>(&self, cc: &mut T) {
        for entry in self.entries.values() {
            entry.trace(cc);
        }
    }
}

impl<'gc> MovieLibraries<'gc> {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            released_sounds: Vec::new(),
        }
    }

    fn get(&self, key: SwfMovie<'gc>) -> Option<&MovieLibrary<'gc>> {
        self.entries.get(&key.as_ptr()).map(LibraryEntry::library)
    }

    fn get_or_insert_mut(&mut self, movie: SwfMovie<'gc>) -> &mut MovieLibrary<'gc> {
        self.entries
            .entry(movie.as_ptr())
            .or_insert_with(|| LibraryEntry::new(movie))
            .library_mut()
    }

    fn known_movies(&self) -> impl Iterator<Item = SwfMovie<'gc>> {
        self.entries.values().map(|entry| entry.movie)
    }

    /// One finalization pass: keep (trace) the libraries of movies that
    /// marking found alive. Returns `true` if any library was newly kept,
    /// in which case marking must resume and the pass be repeated, because
    /// that library's content may reach other movies.
    fn finalize_round(&mut self, fc: &Finalization<'gc>) -> bool {
        let mut changed = false;
        for entry in self.entries.values_mut() {
            if entry.live || entry.movie.is_dead(fc) {
                continue;
            }
            entry.live = true;
            changed = true;
            let anchor = *entry.anchor.get_or_insert_with(|| {
                Gc::new(
                    fc,
                    LibraryAnchor {
                        library: entry.library,
                    },
                )
            });
            Gc::resurrect(fc, anchor);
        }
        changed
    }

    /// Remove the libraries of dead movies and reset for the next cycle.
    /// Returns how many were removed.
    fn finalize_purge(&mut self) -> usize {
        let before = self.entries.len();
        let released = &mut self.released_sounds;
        self.entries.retain(|_, entry| {
            if std::mem::take(&mut entry.live) {
                return true;
            }
            for character in entry.library().characters.values() {
                if let Character::Sound(sound) = character {
                    released.push(*sound);
                }
            }
            false
        });
        before - self.entries.len()
    }
}

/// Symbol library for multiple movies.
#[derive(Collect)]
#[collect(no_drop)]
pub struct Library<'gc> {
    /// All the movie libraries.
    movie_libraries: MovieLibraries<'gc>,

    /// A cache of seen device fonts.
    // TODO: Descriptors shouldn't be stored in fonts. Fonts should be a list that we iterate and ask "do you match". A font can have zero or many names.
    device_fonts: FontMap<'gc>,

    /// "Global" embedded fonts, registered through AVM2 `Font.registerFont`.
    /// These should be checked before any Movie-specific library's own fonts.
    global_fonts: FontMap<'gc>,

    /// A set of which fonts we've asked from the backend already, to help with negative caching.
    /// If we've asked for a specific font, record it here and don't ask again.
    font_lookup_cache: FnvHashSet<FontQuery>,

    /// Cached font sort queries.
    font_sort_cache: FnvHashMap<FontQuery, Vec<Font<'gc>>>,

    /// The implementation names of each default font.
    default_font_names: FnvHashMap<DefaultFont, Vec<String>>,

    /// The cached list of implementations per default font.
    default_font_cache: FnvHashMap<(DefaultFont, bool, bool), Vec<Font<'gc>>>,

    /// Timffle: device fonts appended after the main implementation of every
    /// default font, used for characters the main font lacks (glyph fallback).
    /// Empty unless the frontend sets it (desktop does; the web player renders
    /// device fonts through canvas, where the browser does the fallback).
    default_font_fallbacks: Vec<String>,

    /// A list of the symbols associated with specific AVM2 constructor
    /// prototypes.
    avm2_class_registry: Avm2ClassRegistry<'gc>,
}

impl<'gc> Library<'gc> {
    pub fn empty() -> Self {
        Self {
            movie_libraries: MovieLibraries::new(),
            device_fonts: Default::default(),
            global_fonts: Default::default(),
            font_lookup_cache: Default::default(),
            font_sort_cache: Default::default(),
            default_font_names: Default::default(),
            default_font_cache: Default::default(),
            default_font_fallbacks: Default::default(),
            avm2_class_registry: Default::default(),
        }
    }

    pub fn library_for_movie(&self, movie: SwfMovie<'gc>) -> Option<&MovieLibrary<'gc>> {
        self.movie_libraries.get(movie)
    }

    pub fn library_for_movie_mut(&mut self, movie: SwfMovie<'gc>) -> &mut MovieLibrary<'gc> {
        self.movie_libraries.get_or_insert_mut(movie)
    }

    pub fn known_movies(&self) -> impl Iterator<Item = SwfMovie<'gc>> {
        self.movie_libraries.known_movies()
    }

    /// One pass of the ephemeron finalization described at the top of this
    /// file. Must be called on a fully marked arena. Returns `true` when it
    /// made more objects reachable: the caller then resumes marking and calls
    /// again; once it returns `false` the caller must call `finalize_purge`
    /// before letting the sweep run.
    pub fn finalize_round(&mut self, fc: &Finalization<'gc>) -> bool {
        let classes = self.avm2_class_registry.finalize_round(fc);
        let libraries = self.movie_libraries.finalize_round(fc);
        classes || libraries
    }

    /// Drop the libraries and symbol registrations of movies that the last
    /// `finalize_round` left dead. Returns the number of libraries removed.
    pub fn finalize_purge(&mut self) -> usize {
        self.avm2_class_registry.finalize_purge();
        self.movie_libraries.finalize_purge()
    }

    /// `DefineSound` handles of libraries purged since the last call. The
    /// player hands them to the audio backend once they are no longer playing.
    pub fn take_released_sounds(&mut self) -> Vec<SoundHandle> {
        std::mem::take(&mut self.movie_libraries.released_sounds)
    }

    /// Returns the default Font implementations behind the built in names (ie `_sans`)
    pub fn default_font(
        &mut self,
        name: DefaultFont,
        is_bold: bool,
        is_italic: bool,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Vec<Font<'gc>> {
        // Can't use entry api here as we want to use self for `load_device_font`.
        // Cache the value as this will be looked up a lot, and font lookup by name can be expensive if lots of fonts exist.
        if let Some(cache) = self.default_font_cache.get(&(name, is_bold, is_italic)) {
            return cache.clone();
        }

        let mut result = vec![];
        // First try to find any exactly matching fonts.
        for name in self.default_font_names.entry(name).or_default().clone() {
            let query = FontQuery::new(FontType::Device, name, is_bold, is_italic);
            if let Some(font) = self.get_or_load_exact_device_font(&query, ui, renderer, gc_context)
            {
                result.push(font);
                break; // TODO: Return multiple fonts when it's needed.
            }
        }

        // Nothing found, try a compatible font.
        if result.is_empty() {
            for name in self.default_font_names.entry(name).or_default().clone() {
                let query = FontQuery::new(FontType::Device, name, is_bold, is_italic);
                if let Some(font) = self.device_fonts.find(&query) {
                    result.push(font);
                    break; // TODO: Return multiple fonts when it's needed.
                }
            }
        }

        // Timffle: glyph fallbacks after the main font, e.g. CJK fonts so `_sans`
        // text in Chinese is not dropped when the main font is Latin-only (Flash
        // uses the system's font linking for this).
        if !result.is_empty() {
            for fallback in self.default_font_fallbacks.clone() {
                if let Some(font) = self.get_or_load_device_font(
                    &fallback, is_bold, is_italic, ui, renderer, gc_context,
                ) {
                    let d = font.descriptor();
                    let duplicate = result.iter().any(|f| {
                        let e = f.descriptor();
                        e.name() == d.name() && e.bold() == d.bold() && e.italic() == d.italic()
                    });
                    if !duplicate {
                        result.push(font);
                    }
                }
            }
        }

        self.default_font_cache
            .insert((name, is_bold, is_italic), result.clone());
        result
    }

    /// Timffle: every device font this player knows (`Font.enumerateFonts(true)`):
    /// the ones already loaded for some movie plus the implementations of the
    /// built-in names, which are loaded here if nothing asked for them yet.
    pub fn known_device_fonts(
        &mut self,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Vec<Font<'gc>> {
        for name in [
            DefaultFont::Sans,
            DefaultFont::Serif,
            DefaultFont::Typewriter,
            DefaultFont::JapaneseGothic,
            DefaultFont::JapaneseGothicMono,
            DefaultFont::JapaneseMincho,
        ] {
            self.default_font(name, false, false, ui, renderer, gc_context);
        }
        self.device_fonts.all()
    }

    /// Returns the device font exactly matching the requested options.
    fn get_or_load_exact_device_font(
        &mut self,
        query: &FontQuery,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Option<Font<'gc>> {
        // If we have the exact matching font already, use that
        // TODO: We should instead ask each font if it matches a given name. Partial matches are allowed, and fonts may have any amount of names.
        if let Some(font) = self.device_fonts.get(query) {
            return Some(font);
        }

        // We don't have this font already. Did we ask for it before?
        let new_request = self.font_lookup_cache.insert(query.clone());
        if new_request {
            // First time asking for this font, see if our backend can provide anything relevant
            ui.load_device_font(query, &mut |definition| {
                self.register_device_font(gc_context, renderer, definition)
            });

            // Check again. A backend may or may not have provided some new fonts,
            // and they may or may not be relevant to the one we're asking for.
            if let Some(font) = self.device_fonts.get(query) {
                return Some(font);
            }

            let name = &query.name;
            let is_bold = query.is_bold;
            let is_italic = query.is_italic;
            warn!("Unknown device font \"{name}\" (bold: {is_bold}, italic: {is_italic})");
        }

        None
    }

    /// Returns the device font compatible with the requested options.
    pub fn get_or_load_device_font(
        &mut self,
        name: &str,
        is_bold: bool,
        is_italic: bool,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Option<Font<'gc>> {
        let query = FontQuery::new(FontType::Device, name.to_owned(), is_bold, is_italic);

        // Try to find an exactly matching font.
        if let Some(font) = self.get_or_load_exact_device_font(&query, ui, renderer, gc_context) {
            return Some(font);
        }

        // Fallback: Try to find an existing font to re-use instead of giving up.
        self.device_fonts.find(&query)
    }

    fn sort_device_fonts(
        &mut self,
        query: &FontQuery,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Vec<Font<'gc>> {
        // First, ask the backend to sort the fonts for us.
        let fonts = ui.sort_device_fonts(query, &mut |definition| {
            self.register_device_font(gc_context, renderer, definition)
        });

        let fonts: Vec<Font<'gc>> = fonts
            .iter()
            .filter_map(|font_query| self.device_fonts.get(font_query))
            .collect();

        if !fonts.is_empty() {
            return fonts;
        }

        // When the backend failed (or doesn't support sorting fonts), fall back
        // to loading one font only without sorting.
        let font = self.get_or_load_device_font(
            &query.name,
            query.is_bold,
            query.is_italic,
            ui,
            renderer,
            gc_context,
        );
        font.map(|font| vec![font]).unwrap_or_default()
    }

    pub fn get_or_sort_device_fonts(
        &mut self,
        name: &str,
        is_bold: bool,
        is_italic: bool,
        ui: &dyn UiBackend,
        renderer: &mut dyn RenderBackend,
        gc_context: &Mutation<'gc>,
    ) -> Vec<Font<'gc>> {
        // TODO We should be able to return a &Vec here, but (1) the borrow
        //   checker is too strict and doesn't allow if branching, and
        //   (2) there's no way to insert a value and get a reference to
        //   it at the same time.
        let query = FontQuery::new(FontType::Device, name.to_owned(), is_bold, is_italic);
        if let Some(fonts) = self.font_sort_cache.get(&query) {
            return fonts.clone();
        }

        let fonts = self.sort_device_fonts(&query, ui, renderer, gc_context);
        self.font_sort_cache.insert(query, fonts.clone());
        fonts
    }

    pub fn set_default_font(&mut self, font: DefaultFont, names: Vec<String>) {
        self.default_font_names.insert(font, names);
        self.default_font_cache.clear();
    }

    /// Timffle: see `default_font_fallbacks`.
    pub fn set_default_font_fallbacks(&mut self, names: Vec<String>) {
        self.default_font_fallbacks = names;
        self.default_font_cache.clear();
    }

    pub fn register_device_font(
        &mut self,
        gc_context: &Mutation<'gc>,
        renderer: &mut dyn RenderBackend,
        definition: FontDefinition<'_>,
    ) {
        match definition {
            FontDefinition::SwfTag(tag, encoding) => {
                let font =
                    Font::from_swf_tag(gc_context, renderer, tag, encoding, FontType::Device);
                let name = font.descriptor().name().to_owned();
                let is_bold = font.descriptor().bold();
                let is_italic = font.descriptor().italic();
                tracing::debug!(
                    "Loaded new device font \"{name}\" (bold: {is_bold}, italic: {is_italic}) from swf tag"
                );
                self.device_fonts.register(font);
            }
            FontDefinition::FontFile {
                name,
                is_bold,
                is_italic,
                data,
                index,
            } => {
                let descriptor = FontDescriptor::from_parts(&name, is_bold, is_italic);
                match Font::from_font_file(gc_context, descriptor, data, index, FontType::Device) {
                    Ok(font) => {
                        let name = font.descriptor().name().to_owned();
                        tracing::debug!(
                            "Loaded new device font \"{name}\" (bold: {is_bold}, italic: {is_italic}) from file"
                        );
                        self.device_fonts.register(font);
                    }
                    Err(err) => {
                        warn!(
                            "Failed to load device font \"{name}\" (index {index}) from file: {err}"
                        );
                    }
                }
            }
            FontDefinition::ExternalRenderer {
                name,
                is_bold,
                is_italic,
                font_renderer,
            } => {
                let descriptor = FontDescriptor::from_parts(&name, is_bold, is_italic);
                let font = Font::from_renderer(gc_context, descriptor, font_renderer);
                tracing::debug!(
                    "Loaded new externally rendered font \"{name}\" (bold: {is_bold}, italic: {is_italic})"
                );
                self.device_fonts.register(font);
            }
        }
        self.default_font_cache.clear();
    }

    /// Find a font by its name and parameters.
    pub fn get_embedded_font_by_name(
        &self,
        name: &str,
        font_type: FontType,
        is_bold: bool,
        is_italic: bool,
        movie: Option<SwfMovie<'gc>>,
    ) -> Option<Font<'gc>> {
        let query = FontQuery::new(font_type, name.to_owned(), is_bold, is_italic);
        if let Some(font) = self.global_fonts.find(&query) {
            return Some(font);
        }
        if let Some(movie) = movie
            && let Some(library) = self.library_for_movie(movie)
        {
            if let Some((_, font)) = library.character_by_export_name(&WString::from_utf8(name)) {
                // Exporting a font seems to override font lookup completely.
                return if let Character::Font(font) = font {
                    Some(font)
                } else {
                    None
                };
            }
            if let Some(font) = library.fonts.find(&query) {
                return Some(font);
            }
        }
        None
    }

    pub fn global_fonts(&self) -> Vec<Font<'gc>> {
        self.global_fonts.all()
    }

    pub fn register_global_font(&mut self, font: Font<'gc>) {
        self.global_fonts.register(font);
    }

    /// Get the AVM2 class registry.
    pub fn avm2_class_registry(&self) -> &Avm2ClassRegistry<'gc> {
        &self.avm2_class_registry
    }

    /// Mutate the AVM2 class registry.
    pub fn avm2_class_registry_mut(&mut self) -> &mut Avm2ClassRegistry<'gc> {
        &mut self.avm2_class_registry
    }

    /// Evicts cached font resources that haven't been used, across all device
    /// fonts. Meant to be called once per rendered frame.
    pub fn sweep_font_caches(&self) {
        for font in self.device_fonts.iter_all() {
            font.sweep_caches();
        }
    }
}

#[derive(Collect, Default)]
#[collect(no_drop)]
struct FontMap<'gc>(FnvHashMap<FontQuery, Font<'gc>>);

impl<'gc> FontMap<'gc> {
    pub fn register(&mut self, font: Font<'gc>) {
        self.register_with_descriptor(font, font.descriptor());
    }

    pub fn register_with_descriptor(&mut self, font: Font<'gc>, descriptor: &FontDescriptor) {
        self.0
            .entry(FontQuery::from_descriptor(font.font_type(), descriptor))
            .or_insert(font);
    }

    pub fn get(&self, font_query: &FontQuery) -> Option<Font<'gc>> {
        self.0.get(font_query).copied()
    }

    pub fn find(&self, font_query: &FontQuery) -> Option<Font<'gc>> {
        // The order here is specific, and tested in `tests/swfs/fonts/embed_matching/fallback_preferences`

        // Exact match
        if let Some(font) = self.get(font_query) {
            return Some(font);
        }

        let is_italic = font_query.is_italic;
        let is_bold = font_query.is_bold;

        let mut fallback_query = font_query.clone();
        if is_italic ^ is_bold {
            // If one is set (but not both), then try upgrading to bold italic...
            fallback_query.is_bold = true;
            fallback_query.is_italic = true;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            // and then downgrading to regular
            fallback_query.is_bold = false;
            fallback_query.is_italic = false;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            // and then finally whichever one we don't have set
            fallback_query.is_bold = !is_bold;
            fallback_query.is_italic = !is_italic;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }
        } else {
            // We don't have an exact match and we were either looking for regular or bold-italic

            if is_italic && is_bold {
                // Do we have regular? (unless we already looked for it)
                fallback_query.is_bold = false;
                fallback_query.is_italic = false;
                if let Some(font) = self.get(&fallback_query) {
                    return Some(font);
                }
            }

            // Do we have bold?
            fallback_query.is_bold = true;
            fallback_query.is_italic = false;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            // Do we have italic?
            fallback_query.is_bold = false;
            fallback_query.is_italic = true;
            if let Some(font) = self.get(&fallback_query) {
                return Some(font);
            }

            if !is_bold && !is_italic {
                // Do we have bold italic? (unless we already looked for it)
                fallback_query.is_bold = true;
                fallback_query.is_italic = true;
                if let Some(font) = self.get(&fallback_query) {
                    return Some(font);
                }
            }
        }

        None
    }

    pub fn all(&self) -> Vec<Font<'gc>> {
        self.0.values().copied().collect()
    }

    pub fn iter_all(&self) -> impl Iterator<Item = Font<'gc>> {
        self.0.values().copied()
    }
}
