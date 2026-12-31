//! Fonts for the scripts the main font lacks (feature `shaping`): the
//! system's, looked for where each system keeps them when text needs one.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ab_glyph::{Font, FontRef, VariableFont};
use rustybuzz::ttf_parser::{Face, Tag};
use unicode_script::{Script, UnicodeScript};

/// Where fonts are: every system's places, since those of the others just
/// don't exist.
const FOLDERS: &[&str] = &[
    // Linux: Arch; Debian and Ubuntu; Fedora; openSUSE
    "/usr/share/fonts/noto",
    "/usr/share/fonts/noto-cjk",
    "/usr/share/fonts/TTF",
    "/usr/share/fonts/truetype/noto",
    "/usr/share/fonts/opentype/noto",
    "/usr/share/fonts/truetype/dejavu",
    "/usr/share/fonts/truetype/freefont",
    "/usr/share/fonts/truetype/tlwg",
    "/usr/share/fonts/truetype/wqy",
    "/usr/share/fonts/google-noto-vf",
    "/usr/share/fonts/google-noto",
    "/usr/share/fonts/google-noto-cjk",
    "/usr/share/fonts/google-noto-sans-cjk-fonts",
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts",
    "/usr/share/fonts/dejavu-sans-fonts",
    "/usr/share/fonts/gnu-free",
    "/usr/share/fonts/truetype",
    // Windows
    "C:\\Windows\\Fonts",
    // macOS; iOS too, which sorts them into more folders
    "/System/Library/Fonts",
    "/System/Library/Fonts/Supplemental",
    "/System/Library/Fonts/Core",
    "/System/Library/Fonts/CoreAddition",
    "/System/Library/Fonts/LanguageSupport",
    // Android
    "/system/fonts",
];

/// Files that have a script, best first; Noto's are found by the script's
/// name (see `names`). With the number of the font, in files of several.
fn known(script: Script) -> &'static [(&'static str, u32)] {
    match script {
        Script::Arabic => &[
            ("NotoNaskhArabic-Regular.ttf", 0),
            ("segoeui.ttf", 0),
            ("SFArabic.ttf", 0),
            ("GeezaPro.ttc", 0),
            ("DejaVuSans.ttf", 0),
        ],
        Script::Hebrew => {
            &[("segoeui.ttf", 0), ("SFHebrew.ttf", 0), ("ArialHB.ttc", 0), ("Arial.ttf", 0), ("DejaVuSans.ttf", 0)]
        }
        Script::Devanagari => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("Kohinoor.ttc", 0)],
        Script::Bengali => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("KohinoorBangla.ttc", 0)],
        Script::Gujarati => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("KohinoorGujarati.ttc", 0)],
        Script::Telugu => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("KohinoorTelugu.ttc", 0)],
        Script::Gurmukhi => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("MuktaMahee.ttc", 0)],
        Script::Tamil => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("Tamil Sangam MN.ttc", 0), ("Tamil MN.ttc", 0)],
        Script::Malayalam => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("Malayalam Sangam MN.ttc", 0)],
        Script::Sinhala => &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0), ("Sinhala Sangam MN.ttc", 0)],
        Script::Kannada | Script::Oriya | Script::Ol_Chiki | Script::Sora_Sompeng => {
            &[("Nirmala.ttf", 0), ("Nirmala.ttc", 0)]
        }
        Script::Thai => &[
            ("LeelawUI.ttf", 0),
            ("tahoma.ttf", 0),
            ("ThonburiUI.ttc", 0),
            ("Thonburi.ttc", 0),
            ("Loma.ttf", 0),
            ("Ayuthaya.ttf", 0),
        ],
        Script::Lao => &[("LeelawUI.ttf", 0), ("Lao Sangam MN.ttf", 0), ("Lao MN.ttc", 0)],
        Script::Khmer => &[("LeelawUI.ttf", 0), ("Khmer Sangam MN.ttf", 0), ("Khmer MN.ttc", 0)],
        Script::Myanmar => &[("mmrtext.ttf", 0)],
        Script::Tibetan => &[("himalaya.ttf", 0), ("Kailasa.ttc", 0)],
        Script::Mongolian => &[("monbaiti.ttf", 0)],
        Script::Ethiopic | Script::Nko | Script::Tifinagh | Script::Vai => &[("ebrima.ttf", 0), ("Kefa.ttc", 0)],
        Script::Cherokee | Script::Canadian_Aboriginal => &[("gadugi.ttf", 0)],
        Script::Yi => &[("msyi.ttf", 0)],
        Script::Hiragana | Script::Katakana => &[
            ("NotoSansCJK-Regular.ttc", 0),
            ("NotoSansCJKjp-Regular.otf", 0),
            ("NotoSansCJK-VF.ttc", 0),
            ("NotoSansJP-Regular.otf", 0),
            ("YuGothR.ttc", 0),
            ("msgothic.ttc", 0),
            ("ヒラギノ角ゴシック W3.ttc", 0),
            ("Hiragino Sans GB.ttc", 0),
        ],
        Script::Hangul => &[
            ("NotoSansCJK-Regular.ttc", 1),
            ("NotoSansCJKkr-Regular.otf", 0),
            ("NotoSansCJK-VF.ttc", 1),
            ("NotoSansKR-Regular.otf", 0),
            ("malgun.ttf", 0),
            ("AppleSDGothicNeo.ttc", 0),
        ],
        Script::Bopomofo => &[
            ("NotoSansCJK-Regular.ttc", 3),
            ("NotoSansCJKtc-Regular.otf", 0),
            ("NotoSansCJK-VF.ttc", 3),
            ("msjh.ttc", 0),
            ("PingFang.ttc", 0),
            ("STHeiti Light.ttc", 0),
        ],
        Script::Han => &[
            ("NotoSansCJK-Regular.ttc", 2),
            ("NotoSansCJKsc-Regular.otf", 0),
            ("NotoSansCJK-VF.ttc", 2),
            ("NotoSansSC-Regular.otf", 0),
            ("msyh.ttc", 0),
            ("PingFang.ttc", 0),
            ("Hiragino Sans GB.ttc", 0),
            ("STHeiti Light.ttc", 0),
            ("wqy-microhei.ttc", 0),
        ],
        Script::Latin | Script::Greek | Script::Cyrillic => {
            &[("NotoSans-Regular.ttf", 0), ("NotoSans[wght].ttf", 0), ("Arial.ttf", 0), ("Roboto-Regular.ttf", 0)]
        }
        _ => &[],
    }
}

/// Fonts with some of everything, symbols above all.
const BROAD: &[(&str, u32)] = &[
    ("NotoSansSymbols-Regular.ttf", 0),
    ("NotoSansSymbols2-Regular.ttf", 0),
    ("NotoSansMath-Regular.ttf", 0),
    ("DejaVuSans.ttf", 0),
    ("FreeSans.ttf", 0),
    ("segoeui.ttf", 0),
    ("seguisym.ttf", 0),
    ("Apple Symbols.ttf", 0),
    ("Arial Unicode.ttf", 0),
];

/// The file names to look for, for `script`.
fn names(script: Script) -> Vec<(String, u32)> {
    let mut names = Vec::new();
    if !matches!(script, Script::Common | Script::Inherited | Script::Unknown) {
        // "NotoSansPhagsPa", and "NotoSerifTibetan", which has no Sans.
        let name = script.full_name().replace('_', "");
        let noto = [
            "NotoSans*-Regular.ttf",
            "NotoSans*-Regular.otf",
            "NotoSans*[wght].ttf",
            "NotoSans*[wdth,wght].ttf",
            "NotoSans*-VF.ttf",
            "NotoSans*.ttc",
            "NotoSerif*-Regular.ttf",
            "NotoSerif*[wght].ttf",
            "NotoSerif*-VF.ttf",
            "NotoSerif*.ttc",
            "Lohit-*.ttf",
        ];
        names.extend(noto.iter().map(|n| (n.replace('*', &name), 0)));
    }
    names.extend(known(script).iter().chain(BROAD).map(|&(name, index)| (name.to_string(), index)));
    names
}

type Data = Box<dyn AsRef<[u8]>>;

/// One font found.
pub(super) struct Found {
    data: Data,
    index: u32,
}

impl Found {
    #[cfg(test)]
    fn from_bytes(bytes: Vec<u8>) -> Self {
        Found { data: Box::new(bytes), index: 0 }
    }

    /// The font in the file at `path`, which is one of the system's.
    fn map(path: &Path, index: u32) -> Option<Self> {
        let file = std::fs::File::open(path).ok()?;
        // Those for Chinese, Japanese and Korean have some 20 MB: only load
        // what is used of them.
        // SAFETY: the files in `FOLDERS` belong to the system. Its updates
        // replace them and don't write into them, and other fonts readers
        // (browsers, fontconfig's users) count on that too.
        let data = unsafe { memmap2::Mmap::map(&file) }.ok()?;
        Self::check(Box::new(data), index)
    }

    /// The font in the file at `path`, which may be anywhere.
    fn read(path: &Path) -> Option<Self> {
        Self::check(Box::new(std::fs::read(path).ok()?), 0)
    }

    fn check(data: Data, index: u32) -> Option<Self> {
        let found = Found { data, index };
        (found.outlines().is_some() && found.face().is_some()).then_some(found)
    }

    /// To look up and shape characters. Quick: only finds the tables.
    pub(super) fn face(&self) -> Option<Face<'_>> {
        let mut face = Face::parse((*self.data).as_ref(), self.index).ok()?;
        // Some fonts of every weight are thin unless told otherwise.
        face.set_variation(Tag::from_bytes(b"wght"), 400.0);
        Some(face)
    }

    /// To draw characters.
    pub(super) fn outlines(&self) -> Option<FontRef<'_>> {
        let mut font = FontRef::try_from_slice_and_index((*self.data).as_ref(), self.index).ok()?;
        font.set_variation(b"wght", 400.0);
        font.units_per_em().is_some().then_some(font)
    }
}

/// The other fonts, opened when text needs them.
#[derive(Default)]
pub(super) struct Fallback {
    /// Asked before the system's: `LIMITLESS_UI_FALLBACK_FONTS`.
    own: Vec<PathBuf>,
    system: bool,
    fonts: RefCell<Vec<Rc<Found>>>,
    /// Their places in `fonts`; `None` for files that aren't fonts.
    opened: RefCell<HashMap<(PathBuf, u32), Option<usize>>>,
    /// Which fonts to ask for a script, in this order.
    by_script: RefCell<HashMap<Script, Rc<[usize]>>>,
}

impl Fallback {
    pub(super) fn system() -> Self {
        let own = std::env::var_os("LIMITLESS_UI_FALLBACK_FONTS");
        let own = own.map_or_else(Vec::new, |paths| std::env::split_paths(&paths).collect());
        Fallback { own, system: true, ..Self::default() }
    }

    /// Only these, for any script.
    #[cfg(test)]
    pub(super) fn from_bytes(fonts: Vec<Vec<u8>>) -> Self {
        let fonts = fonts.into_iter().map(|bytes| Rc::new(Found::from_bytes(bytes))).collect();
        Fallback { fonts: RefCell::new(fonts), ..Self::default() }
    }

    pub(super) fn font(&self, i: usize) -> Rc<Found> {
        self.fonts.borrow()[i].clone()
    }

    /// The first font that has all of `chars`, which are of `script`.
    pub(super) fn find(&self, chars: &[char], script: Script) -> Option<usize> {
        self.fonts_for(script).iter().copied().find(|&i| {
            let font = self.font(i);
            let has = font.face().is_some_and(|face| chars.iter().all(|&c| face.glyph_index(c).is_some()));
            has
        })
    }

    fn fonts_for(&self, script: Script) -> Rc<[usize]> {
        if let Some(known) = self.by_script.borrow().get(&script) {
            return known.clone();
        }
        let mut fonts: Vec<usize> = Vec::new();
        if self.system {
            let own = self.own.iter().filter_map(|path| self.open(path, 0, || Found::read(path)));
            fonts.extend(own);
            for (name, index) in names(script) {
                let path = |folder: &&str| Path::new(folder).join(&name);
                let first = FOLDERS.iter().map(path).find_map(|p| self.open(&p, index, || Found::map(&p, index)));
                fonts.extend(first);
            }
        } else {
            fonts.extend(0..self.fonts.borrow().len());
        }
        let fonts: Rc<[usize]> = fonts.into();
        self.by_script.borrow_mut().insert(script, fonts.clone());
        fonts
    }

    fn open(&self, path: &Path, index: u32, load: impl FnOnce() -> Option<Found>) -> Option<usize> {
        *self.opened.borrow_mut().entry((path.to_path_buf(), index)).or_insert_with(|| {
            let font = load()?;
            let mut fonts = self.fonts.borrow_mut();
            // As many as a glyph's font number can tell apart.
            (fonts.len() < usize::from(u8::MAX)).then(|| {
                fonts.push(Rc::new(font));
                fonts.len() - 1
            })
        })
    }
}

/// The script to look for a font for `c` by; `han`: the one Chinese
/// characters are written for here, if the text around tells.
pub(super) fn script_of(c: char, han: Option<Script>) -> Script {
    match c.script() {
        Script::Han => han.unwrap_or_else(han_by_locale),
        // Punctuation all of East Asia uses, and wide letters.
        Script::Common if matches!(c, '\u{3000}'..='\u{33ff}' | '\u{fe30}'..='\u{fe4f}' | '\u{ff00}'..='\u{ffef}') => {
            han.unwrap_or_else(han_by_locale)
        }
        script => script,
    }
}

/// Which font Chinese characters come from, when the text around doesn't
/// tell: they look different in each language. By the user's language, on
/// systems that say it in the environment.
fn han_by_locale() -> Script {
    let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    let locale = set("LC_ALL").or_else(|| set("LC_CTYPE")).or_else(|| set("LANG")).unwrap_or_default();
    match locale.get(..2) {
        Some("ja") => Script::Hiragana,
        Some("ko") => Script::Hangul,
        Some("zh") if ["TW", "HK", "MO"].iter().any(|r| locale[2..].contains(r)) => Script::Bopomofo,
        _ => Script::Han,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noto_fonts_are_found_by_name() {
        let names = |s| names(s).into_iter().map(|n| n.0).collect::<Vec<_>>();
        assert_eq!(names(Script::Devanagari)[0], "NotoSansDevanagari-Regular.ttf");
        assert!(names(Script::Tibetan).contains(&"NotoSerifTibetan-Regular.ttf".to_string()));
        assert!(names(Script::Phags_Pa).contains(&"NotoSansPhagsPa-Regular.ttf".to_string()));
        assert_eq!(names(Script::Common).len(), BROAD.len());
    }

    #[test]
    fn chinese_characters_follow_the_text_around() {
        for c in ['世', '，', '「'] {
            assert_eq!(script_of(c, Some(Script::Hiragana)), Script::Hiragana);
        }
        assert_eq!(script_of('ก', Some(Script::Hiragana)), Script::Thai);
        assert_eq!(script_of('≤', None), Script::Common);
    }

    #[test]
    fn nothing_is_opened_before_it_is_needed() {
        let fonts = Fallback::system();
        assert!(fonts.fonts.borrow().is_empty());
        // What there is depends on the machine; asking twice gives the same.
        let first = fonts.find(&['न', 'म'], Script::Devanagari);
        let opened = fonts.fonts.borrow().len();
        assert_eq!(fonts.find(&['न', 'म'], Script::Devanagari), first);
        assert_eq!(fonts.fonts.borrow().len(), opened);
        if let Some(i) = first {
            assert!(fonts.font(i).face().unwrap().glyph_index('स').is_some());
        }
        assert_eq!(fonts.find(&['\u{e123}'], Script::Unknown), None, "private use");
    }
}
